// Tests updates with the real app: an old version, a new one, and a server on this computer that
// also offers forged updates. Uses keys that only exist for this test. The server also plays the
// counter for installations.
//
// Usage: npm run test:updates
//
// On Windows, it installs the app for the current user and removes it afterwards. On Linux, the
// app only announces updates, so nothing is installed there.

import { spawn, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { archiveApp } from './package-macos.mjs';
import { config, read, ROOT, run, tauriBuild } from './project.mjs';
import { manifest, sign } from './update-files.mjs';

const [OLD, NEW] = ['0.0.1', '0.0.2'];
const PORT = 1421;
const FOLDER = join(ROOT, 'target/update-test');
const system = process.platform;

rmSync(FOLDER, { recursive: true, force: true });
mkdirSync(FOLDER, { recursive: true });

function createKey(name) {
  const file = join(FOLDER, name);
  const tauri = join(ROOT, 'node_modules/@tauri-apps/cli/tauri.js');
  run(process.execPath, [tauri, 'signer', 'generate', '--ci', '--write-keys', file], { stdio: 'ignore' });
  return {
    pubkey: readFileSync(`${file}.pub`, 'utf8').trim(),
    env: {
      TAURI_SIGNING_PRIVATE_KEY: readFileSync(file, 'utf8').trim(),
      TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '',
    },
  };
}
const ours = createKey('ours');
const foreign = createKey('foreign');

/** Builds a version for this test and returns the package for the updater, or the program. */
function build(version) {
  const override = {
    version,
    build: { beforeBuildCommand: 'npm run build -- --mode update-test' },
    bundle: { macOS: { signingIdentity: '-' } },
    plugins: {
      updater: {
        endpoints: [`http://localhost:${PORT}/latest.json`],
        pubkey: ours.pubkey,
        // Only for the server on this computer.
        dangerousInsecureTransportProtocol: true,
      },
    },
  };
  const bundles = { darwin: ['--bundles', 'app'], win32: ['--bundles', 'nsis'] }[system] ?? ['--no-bundle'];
  tauriBuild('direct', [
    ...['--debug', ...bundles, '--features', 'self-test'],
    ...['--config', JSON.stringify(override)],
  ]);
  const bundle = join(ROOT, 'target/debug/bundle');
  if (system === 'darwin') {
    const app = join(FOLDER, version, `${config.productName}.app`);
    cpSync(join(bundle, `macos/${config.productName}.app`), app, { recursive: true, verbatimSymlinks: true });
    return app;
  }
  const isInstaller = (name) => name.includes(`_${version}_`) && name.endsWith('-setup.exe');
  const file =
    system === 'win32'
      ? join(bundle, 'nsis', readdirSync(join(bundle, 'nsis')).find(isInstaller))
      : join(ROOT, 'target/debug/hizz');
  const copy = join(FOLDER, `${version}${system === 'win32' ? '-setup.exe' : ''}`);
  cpSync(file, copy);
  return copy;
}

const oldPackage = build(OLD);
const newPackage = system === 'linux' ? undefined : build(NEW);

/** Installs the old version. Returns its program and how to find out its version. */
function install() {
  if (system === 'darwin') {
    const plist = join(oldPackage, 'Contents/Info.plist');
    return {
      program: join(oldPackage, 'Contents/MacOS/hizz'),
      version: () => read('/usr/libexec/PlistBuddy', ['-c', 'Print CFBundleShortVersionString', plist]).trim(),
    };
  }
  if (system === 'win32') {
    run(oldPackage, ['/S']);
    const program = join(process.env.LOCALAPPDATA, config.productName, 'hizz.exe');
    const command = `(Get-Item '${program}').VersionInfo.ProductVersion`;
    return { program, version: () => read('powershell', ['-NoProfile', '-Command', command]).trim() };
  }
  return { program: oldPackage, version: () => OLD };
}
const { program, version: installedVersion } = install();

/** What the server offers, one after the other. The last one stays. */
function offers() {
  if (!newPackage) return [{ file: Buffer.alloc(0), entry: () => ({}) }];
  let file = newPackage;
  if (system === 'darwin') {
    file = join(FOLDER, 'update.app.tar.gz');
    archiveApp(newPackage, file);
  }
  const genuine = readFileSync(file);
  const changed = Buffer.from(genuine);
  changed[changed.length >> 1] ^= 1;
  const url = `http://localhost:${PORT}/update`;
  const signature = sign(file, NEW, ours.env);
  return [
    { name: 'signed with another key', file: genuine, signature: sign(file, NEW, foreign.env) },
    { name: 'changed after it was signed', file: changed, signature },
    { name: 'signed for another version', file: genuine, signature: sign(file, OLD, ours.env) },
    { name: 'genuine', file: genuine, signature },
  ].map(({ signature, ...offer }) => ({ ...offer, entry: { url, signature } }));
}
const available = offers();

let requests = [];
let current = available[0];
let counterWorks = true;
const server = createServer((request, response) => {
  requests.push(request.url);
  if (request.url.startsWith('/count/')) {
    response.writeHead(counterWorks && request.method === 'POST' ? 204 : 503).end();
  } else if (request.url === '/latest.json') {
    const count = requests.filter((url) => url === request.url).length;
    current = available[Math.min(count, available.length) - 1];
    const { entry } = current;
    const content = manifest(NEW, { macos: entry, windows: entry, linux: `http://localhost:${PORT}/` });
    response.setHeader('Content-Type', 'application/json').end(JSON.stringify(content));
  } else {
    response.setHeader('Content-Length', current.file.length).end(current.file);
  }
});
await new Promise((resolve) => server.listen(PORT, 'localhost', resolve));

/** Starts the old version, lets it test itself and returns its exit code. */
async function play(plan, folder) {
  requests = [];
  const env = {
    ...process.env,
    SELF_TEST_PLAN: plan,
    SELF_TEST_VERSION: OLD,
    SELF_TEST_FOLDER: join(FOLDER, folder),
    SELF_TEST_SERVER: `http://localhost:${PORT}/count/`,
  };
  const app = spawn(program, [], { env, stdio: 'inherit' });
  // The system pauses the UI while its window is hidden, so the app cannot stop itself then.
  const timer = setTimeout(() => app.kill(), 60_000);
  const code = await new Promise((resolve, reject) => app.on('exit', resolve).on('error', reject));
  clearTimeout(timer);
  return code;
}

function expect(what, actual, expected) {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
    throw new Error(`${what}: ${JSON.stringify(actual)} instead of ${JSON.stringify(expected)}`);
  }
  console.log(`ok      ${what}`);
}

/** Waits for the new version, which the updater starts, and stops it. */
async function newVersionRuns() {
  const list = () =>
    system === 'win32'
      ? spawnSync('powershell', ['-NoProfile', '-Command', `(Get-Process hizz -ErrorAction SilentlyContinue | Where-Object Path -eq '${program}').Id`])
      : spawnSync('pgrep', ['-f', program]);
  for (let attempt = 0; attempt < 60; attempt += 1) {
    const ids = list().stdout.toString().split(/\s+/).filter(Boolean).map(Number);
    if (ids.length > 0 && existsSync(program) && installedVersion() === NEW) {
      // It has to stay open, not only to start.
      await new Promise((resolve) => setTimeout(resolve, 3000));
      const running = list().stdout.toString().split(/\s+/).filter(Boolean).map(Number);
      for (const id of running) process.kill(id);
      return running.length > 0;
    }
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  return false;
}

try {
  expect('the user declines', await play('decline', 'declined'), 0);
  expect('no request before and after declining', requests, []);
  expect('the app starts again', await play('decided', 'declined'), 0);
  expect('no question and no request after a restart', requests, []);

  const name = { darwin: 'macos', win32: 'windows' }[system] ?? 'linux';
  counterWorks = false;
  expect('the user agrees to be counted', await play('count', 'counted'), 0);
  expect('one report after consent', requests, [`/count/new/${name}`]);
  counterWorks = true;
  expect('the app starts again', await play('decided', 'counted'), 0);
  expect('a failed report is sent again', requests, [`/count/new/${name}`]);
  expect('the app starts again', await play('decided', 'counted'), 0);
  expect('no second report in the same month', requests, []);
  const file = join(FOLDER, 'counted/statistics.json');
  const stored = JSON.parse(readFileSync(file, 'utf8'));
  stored.reported.month = '2020-01';
  writeFileSync(file, JSON.stringify(stored));
  expect('the app starts in another month', await play('decided', 'counted'), 0);
  expect('it reports itself as active', requests, [`/count/active/${name}`]);

  if (newPackage) {
    expect('version before the update', installedVersion(), OLD);
    await play('install', 'accepted');
    expect('the new version runs after one click', await newVersionRuns(), true);
    const names = available.slice(0, -1).map(({ name }) => name);
    expect(`refused: ${names.join(', ')}`, requests, available.flatMap(() => ['/latest.json', '/update']));
  } else {
    expect('the user learns about the new version', await play('announce', 'accepted'), 0);
    expect('one request after consent', requests, ['/latest.json']);
  }
} finally {
  server.close();
  if (system === 'win32') run(join(program, '../uninstall.exe'), ['/S']);
}
