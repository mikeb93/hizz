// Builds the website for a published release.
//
// Usage: node scripts/website.mjs <version> <folder with the files of the release> <new folder>
//
// WEBSITE_CONTACT contains the contact details for the legal pages as JSON with the texts "name",
// "street", "city" and "mail". They are only on the website, so do not print or commit them.

import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { config, ROOT, run, updater } from './project.mjs';
import { checkSignature } from './update-files.mjs';

const PACKAGES = { macos: 'macos.dmg', windows: 'windows-x64-setup.exe', linux: 'linux-amd64.deb' };
const CONTACT = ['name', 'street', 'city', 'mail'];
/** Cloudflare Pages does not accept larger files. */
const MAX_SIZE = 25 * 2 ** 20;

const escape = (text) =>
  text.replace(/[&<>"']/g, (character) => `&#${character.charCodeAt(0)};`);

/** Replaces every {{name}} in a page. Fails if there is no value for one of them. */
export function fill(page, values) {
  return page.replace(/\{\{([\w.]+)\}\}/g, (_, name) => {
    if (!Object.hasOwn(values, name)) throw new Error(`there is no value for {{${name}}}`);
    return escape(values[name]);
  });
}

/** Reads the contact details. The messages must not contain them, because logs are public. */
export function parseContact(text) {
  let contact;
  try {
    contact = JSON.parse(text ?? '');
  } catch {
    throw new Error('WEBSITE_CONTACT is missing or not valid JSON');
  }
  for (const name of CONTACT) {
    if (typeof contact?.[name] !== 'string' || !contact[name].trim()) {
      throw new Error(`"${name}" is missing in WEBSITE_CONTACT`);
    }
  }
  return Object.fromEntries(CONTACT.map((name) => [name, contact[name]]));
}

/** Checks that the file for updates matches the version and that the app will accept the updates. */
export function checkUpdates(latest, version, readUpdate) {
  if (latest.version !== version) throw new Error(`the updates are for version ${latest.version}`);
  const address = new URL('.', updater.endpoints[0]).href;
  for (const [platform, { url, signature }] of Object.entries(latest.platforms)) {
    // The app only opens the website there.
    if (platform.startsWith('linux') && url === config.bundle.homepage) continue;
    if (!url.startsWith(address)) throw new Error(`${platform} loads its update from ${url}`);
    const signedVersion = checkSignature(readUpdate(url.slice(address.length)), signature, updater.pubkey);
    if (signedVersion !== version) throw new Error(`${platform} is signed for version ${signedVersion}`);
  }
}

function build(version, release, output) {
  const contact = parseContact(process.env.WEBSITE_CONTACT);
  if (existsSync(output)) throw new Error(`${output} already exists`);
  cpSync(join(ROOT, 'website'), output, { recursive: true });

  const checksums = readFileSync(join(release, 'SHA256SUMS'), 'utf8').split('\n');
  const values = { ...contact, version };
  const sizes = {};
  mkdirSync(join(output, 'downloads'));
  for (const [system, ending] of Object.entries(PACKAGES)) {
    const name = `${config.productName}-${version}-${ending}`;
    const content = readFileSync(join(release, name));
    const checksum = createHash('sha256').update(content).digest('hex');
    if (!checksums.includes(`${checksum}  ${name}`)) throw new Error(`${name} does not match SHA256SUMS`);
    writeFileSync(join(output, 'downloads', name), content);
    values[`${system}.sha256`] = checksum;
    sizes[`${system}.size`] = content.length / 1e6;
  }

  run('unzip', ['-q', join(release, `website-updates-v${version}.zip`), '-d', output]);
  const updates = join(output, 'updates');
  const latest = JSON.parse(readFileSync(join(updates, 'latest.json'), 'utf8'));
  checkUpdates(latest, version, (name) => readFileSync(join(updates, name)));

  for (const name of readdirSync(output).filter((file) => file.endsWith('.html'))) {
    const page = readFileSync(join(output, name), 'utf8');
    const language = /<html lang="(\w+)"/.exec(page)[1];
    const format = new Intl.NumberFormat(language, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    const localSizes = Object.entries(sizes).map(([key, size]) => [key, format.format(size)]);
    writeFileSync(join(output, name), fill(page, { ...values, ...Object.fromEntries(localSizes) }));
  }

  for (const entry of readdirSync(output, { recursive: true, withFileTypes: true })) {
    const file = join(entry.parentPath, entry.name);
    if (entry.isFile() && readFileSync(file).length > MAX_SIZE) throw new Error(`${file} is too large`);
  }
  console.log(`Ready: version ${version} in ${output}`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [version, release, output] = process.argv.slice(2);
  if (!output) throw new Error('usage: node scripts/website.mjs <version> <release> <output>');
  build(version, release, output);
}
