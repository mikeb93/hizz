// Signs the packages for updates and creates the file in which the app looks for new versions.
//
// Usage: node scripts/update-files.mjs <folder with packages> <new folder>
//
// The new folder has to be available as "updates" on the website. TAURI_SIGNING_PRIVATE_KEY and
// TAURI_SIGNING_PRIVATE_KEY_PASSWORD contain the key. Nothing else needs it, so it is only
// available to this step of a release.

import { createHash, createPublicKey, verify } from 'node:crypto';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { config, ROOT, run, updater, version } from './project.mjs';

export const MACOS_UPDATE = 'macos.app.tar.gz';
const WINDOWS_UPDATE = 'windows-x64-setup.exe';

const decode = (text) => Buffer.from(text, 'base64');
const lines = (text) => decode(text).toString().split(/\r?\n/);

/**
 * Checks a signature like the app does, and returns the version it was made for. A key that does
 * not belong to the one in the app would lock out everyone who has installed it.
 */
export function checkSignature(content, signature, publicKey) {
  // Both formats are described at https://jedisct1.github.io/minisign/
  const key = decode(lines(publicKey)[1] ?? '');
  const [, main, comment, global] = lines(signature);
  const [mainPart, globalPart] = [decode(main ?? ''), decode(global ?? '')];
  if (key.length !== 42 || mainPart.length !== 74) throw new Error('unknown format of key or signature');
  if (!key.subarray(2, 10).equals(mainPart.subarray(2, 10))) {
    throw new Error('the signature was made with a different key than the one in the app');
  }
  const ed25519 = createPublicKey({
    key: { kty: 'OKP', crv: 'Ed25519', x: key.subarray(10).toString('base64url') },
    format: 'jwk',
  });
  const hash = createHash('blake2b512').update(content).digest();
  const trusted = comment.replace(/^trusted comment: /, '');
  const isValid =
    mainPart.toString('latin1', 0, 2) === 'ED' &&
    verify(null, hash, ed25519, mainPart.subarray(10)) &&
    verify(null, Buffer.concat([mainPart.subarray(10), Buffer.from(trusted)]), ed25519, globalPart);
  if (!isValid) throw new Error('the signature is not valid');
  return /(?:^|\t)version:([^\t]+)/.exec(trusted)?.[1];
}

/** Signs a file for a version. The key comes from the environment. */
export function sign(file, forVersion, env = {}) {
  const tauri = join(ROOT, 'node_modules/@tauri-apps/cli/tauri.js');
  run(process.execPath, [tauri, 'signer', 'sign', '--app-version', forVersion, file], {
    env: { ...process.env, ...env },
    // It would print the signature, which only makes the log longer.
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  return readFileSync(`${file}.sig`, 'utf8').trim();
}

/** Content of the file in which the app looks for new versions. */
export function manifest(forVersion, { macos, windows, linux }) {
  const platforms = {
    ...(macos && { 'darwin-aarch64': macos, 'darwin-x86_64': macos }),
    ...(windows && { 'windows-x86_64': windows }),
    // The app only opens the download page there, so there is nothing to sign.
    'linux-x86_64': { url: linux, signature: '' },
  };
  return { version: forVersion, pub_date: new Date().toISOString(), platforms };
}

function create(packages, output) {
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY) throw new Error('TAURI_SIGNING_PRIVATE_KEY is not set');
  mkdirSync(output, { recursive: true });
  const address = new URL('.', updater.endpoints[0]);
  const publish = (ending) => {
    const name = `${config.productName}-${version}-${ending}`;
    // Signed outside of the new folder, so that it only contains what belongs on the website.
    const signature = sign(join(packages, name), version);
    const signedVersion = checkSignature(readFileSync(join(packages, name)), signature, updater.pubkey);
    if (signedVersion !== version) throw new Error(`${name} is signed for version ${signedVersion}`);
    copyFileSync(join(packages, name), join(output, basename(name)));
    return { url: new URL(name, address).href, signature };
  };
  const macos = publish(MACOS_UPDATE);
  const windows = publish(WINDOWS_UPDATE);
  const content = manifest(version, { macos, windows, linux: config.bundle.homepage });
  writeFileSync(join(output, 'latest.json'), `${JSON.stringify(content, null, 2)}\n`);
  console.log(`Ready: ${output}`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [packages, output] = process.argv.slice(2);
  if (!packages || !output) throw new Error('two folders are needed, see the start of this file');
  create(packages, output);
}
