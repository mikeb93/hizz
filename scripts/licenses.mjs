// Collects the license texts of everything that ends up in the app: Rust crates that are
// compiled in for this system, and npm packages that are part of the UI.
// The result becomes the module `virtual:licenses`, see vite.config.ts.

import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
/** The npm packages whose code runs in the app. All others are only tools. */
const NPM_PACKAGES = ['svelte', '@tauri-apps/api'];
/** Crates that bring a C library with its own license, and the folder it is in. */
const BUNDLED_LIBRARIES = { 'opusic-sys': 'opus' };
const LICENSE_FILE = /^(licen[cs]e|copying|copyright|notice|unlicense)/i;

/** Some packages only name their license. The first match is used, `{authors}` is filled in. */
const STANDARD_TEXTS = ['MIT', 'BSD-3-Clause', 'BSL-1.0'];
const MPL = /^Mozilla Public License,? Version 2\.0/i;

/** License files in a folder. Some packages have a folder of their own for them. */
function licenseTexts(folder) {
  const texts = [];
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    const path = join(folder, entry.name);
    if (entry.isFile() && LICENSE_FILE.test(entry.name) && !/\.(rs|py|js|html)$/.test(entry.name)) {
      texts.push(readFileSync(path, 'utf8'));
    } else if (entry.isDirectory() && /^licen[cs]es?$/i.test(entry.name)) {
      texts.push(...licenseTexts(path));
    }
  }
  return texts;
}

/** One program for both kinds of Mac contains the packages of both. */
const UNIVERSAL = ['aarch64-apple-darwin', 'x86_64-apple-darwin'];

function rustPackages(target, features) {
  if (target === 'universal-apple-darwin') {
    const both = UNIVERSAL.flatMap((system) => rustPackages(system, features));
    return [...new Map(both.map((entry) => [entry.source, entry])).values()];
  }
  const run = (command, args) =>
    execFileSync(command, args, { cwd: ROOT, encoding: 'utf8', maxBuffer: 1 << 28 });
  target ??= /host: (.+)/.exec(run('rustc', ['-vV']))[1];
  const metadata = JSON.parse(
    run('cargo', [
      ...['metadata', '--format-version', '1', '--locked', '--filter-platform', target],
      ...features.flatMap((feature) => ['--features', `app/${feature}`]),
    ]),
  );
  const packages = new Map(metadata.packages.map((entry) => [entry.id, entry]));
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  // Macros and build scripts run during the build and are not part of the app.
  const isMacro = (id) => packages.get(id).targets.some((part) => part.kind.includes('proc-macro'));
  const app = metadata.packages.find((entry) => entry.name === 'app' && entry.source === null);
  const found = new Set([app.id]);
  for (const id of found) {
    for (const { pkg, dep_kinds: kinds } of nodes.get(id).deps) {
      if (kinds.some(({ kind }) => kind === null) && !isMacro(pkg)) found.add(pkg);
    }
  }
  return [...found]
    .map((id) => packages.get(id))
    .filter((entry) => entry.source !== null)
    .map((entry) => ({ ...entry, folder: dirname(entry.manifest_path) }))
    .map((entry) => ({
      name: entry.name,
      version: entry.version,
      license: entry.license ?? 'see text',
      authors: entry.authors,
      source: `https://crates.io/crates/${entry.name}/${entry.version}`,
      texts: [
        ...licenseTexts(entry.folder),
        ...(entry.name in BUNDLED_LIBRARIES
          ? licenseTexts(join(entry.folder, BUNDLED_LIBRARIES[entry.name]))
          : []),
      ],
    }));
}

function npmPackages() {
  return NPM_PACKAGES.map((name) => {
    const folder = join(ROOT, 'node_modules', name);
    const { version, license, author } = JSON.parse(readFileSync(join(folder, 'package.json')));
    return {
      name,
      version,
      license,
      authors: author ? [author.name ?? author] : [],
      source: `https://www.npmjs.com/package/${name}/v/${version}`,
      texts: licenseTexts(folder),
    };
  });
}

/** The Rust standard library is part of every program, but not in the list of packages. */
function standardLibrary() {
  const version = /release: (.+)/.exec(execFileSync('rustc', ['-vV'], { encoding: 'utf8' }))[1];
  return {
    name: 'Rust standard library',
    version,
    license: 'MIT OR Apache-2.0',
    authors: ['The Rust Project contributors'],
    source: 'https://github.com/rust-lang/rust',
    texts: [],
  };
}

/** Windows programs contain a small library from Microsoft that starts the web view. */
function webViewLoader(packages) {
  if (!packages.some(({ name }) => name === 'webview2-com-sys')) return [];
  return [
    {
      name: 'Microsoft Edge WebView2 Loader',
      version: '',
      license: 'BSD-3-Clause',
      authors: ['Microsoft Corporation'],
      source: 'https://www.nuget.org/packages/Microsoft.Web.WebView2',
      texts: [readFileSync(join(ROOT, 'scripts/license-texts/WebView2.txt'), 'utf8')],
    },
  ];
}

/** Text for a package that only names its license. */
function standardText({ name, license, authors }, all) {
  const choices = license.split(/ OR |\//);
  if (choices.includes('MPL-2.0')) {
    const text = all.flatMap(({ texts }) => texts).find((text) => MPL.test(text.trim()));
    if (text) return text;
  }
  const choice = STANDARD_TEXTS.find((standard) => choices.includes(standard));
  if (!choice) throw new Error(`No license text for ${name} (${license})`);
  const holders = authors.map((author) => author.replace(/ *<.*>/, '')).join(', ');
  return readFileSync(join(ROOT, 'scripts/license-texts', `${choice}.txt`), 'utf8').replace(
    '{authors}',
    holders || `the ${name} authors`,
  );
}

/** Packages in alphabetical order, including those of optional features. Equal texts are stored once, packages refer to them. */
export function collectLicenses(target, features = []) {
  const texts = [];
  const known = new Map();
  const crates = rustPackages(target, features);
  const all = [standardLibrary(), ...webViewLoader(crates), ...crates, ...npmPackages()];
  for (const entry of all) {
    if (entry.texts.length === 0) entry.texts = [standardText(entry, all)];
  }
  const packages = all.map(({ texts: own, ...rest }) => ({
    ...rest,
    texts: own.map((text) => {
      const tidy = text.replaceAll('\r', '').trim();
      const key = tidy.replaceAll(/\s+/g, ' ');
      if (!known.has(key)) known.set(key, texts.push(tidy) - 1);
      return known.get(key);
    }),
  }));
  packages.sort((a, b) => a.name.localeCompare(b.name, 'en'));
  return { packages, texts };
}
