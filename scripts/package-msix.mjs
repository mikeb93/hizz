// MSIX for the Microsoft Store. Tauri cannot build this format, so the tools of the
// Windows SDK are used directly. The Store signs the package after its review.
//
// The identity comes from Partner Center (Product identity) through these variables:
// MSIX_IDENTITY_NAME, MSIX_PUBLISHER and MSIX_PUBLISHER_NAME. Without them, the package
// gets a made-up identity and is for testing only.

import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { config, ROOT, run, tauriBuild, version } from './project.mjs';

const FOLDER = join(ROOT, 'target/msix');
const ICONS = join(ROOT, 'src-tauri/icons');
const LANGUAGES = ['en-US', 'de-DE'];

/** Icons in the package and the files they come from. */
const ASSETS = {
  'StoreLogo.png': 'StoreLogo.png',
  'Square150x150Logo.png': 'Square150x150Logo.png',
  'Square44x44Logo.png': 'Square44x44Logo.png',
  // Shown in the task bar and in Explorer without a coloured tile behind them.
  'Square44x44Logo.targetsize-32_altform-unplated.png': '32x32.png',
  'Square44x44Logo.targetsize-44_altform-unplated.png': 'Square44x44Logo.png',
  'Square44x44Logo.targetsize-64_altform-unplated.png': '64x64.png',
  'Square44x44Logo.targetsize-256_altform-unplated.png': '128x128@2x.png',
};

/** Path of a tool in the newest installed Windows SDK. */
function sdkTool(name) {
  const root = join(process.env['ProgramFiles(x86)'], 'Windows Kits/10/bin');
  const versions = readdirSync(root)
    .filter((entry) => existsSync(join(root, entry, 'x64', name)))
    .sort((a, b) => a.localeCompare(b, 'en', { numeric: true }));
  if (versions.length === 0) throw new Error(`${name} is missing, install the Windows SDK`);
  return join(root, versions.at(-1), 'x64', name);
}

const escape = (text) =>
  text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('"', '&quot;');

export function manifest(environment = process.env) {
  const names = ['MSIX_IDENTITY_NAME', 'MSIX_PUBLISHER', 'MSIX_PUBLISHER_NAME'];
  const given = names.map((name) => environment[name]).filter(Boolean);
  if (given.length !== 0 && given.length !== names.length) {
    throw new Error(`set all of ${names.join(', ')} or none`);
  }
  const [identity, publisher, publisherName] =
    given.length > 0 ? given : [`${config.productName}.Test`, 'CN=Test', 'Test'];
  // The same file types as on macOS.
  const { fileAssociations } = JSON.parse(
    readFileSync(join(ROOT, 'src-tauri/tauri.macos.conf.json'), 'utf8'),
  ).bundle;
  const values = {
    IDENTITY: identity,
    PUBLISHER: publisher,
    PUBLISHER_NAME: publisherName,
    // The Store reserves the fourth part.
    VERSION: `${version}.0`,
    NAME: config.productName,
    PROGRAM: `${config.mainBinaryName}.exe`,
    DESCRIPTION: config.bundle.shortDescription,
    LANGUAGES: LANGUAGES.map((language) => `<Resource Language="${language}" />`),
    FILE_TYPES: fileAssociations
      .flatMap(({ ext }) => ext)
      .map((ending) => `<uap:FileType>.${ending}</uap:FileType>`),
  };
  const template = readFileSync(join(ROOT, 'src-tauri/windows/AppxManifest.xml'), 'utf8');
  return template.replaceAll(/\{([A-Z_]+)\}/g, (_, key) => {
    const value = values[key];
    if (value === undefined) throw new Error(`unknown placeholder ${key}`);
    return Array.isArray(value) ? value.join('') : escape(value);
  });
}

export function buildMsix() {
  tauriBuild('msstore', ['--no-bundle']);
  const program = 'target/release/hizz.exe';
  rmSync(FOLDER, { recursive: true, force: true });
  const content = join(FOLDER, 'content');
  mkdirSync(join(content, 'Assets'), { recursive: true });
  cpSync(join(ROOT, program), join(content, `${config.mainBinaryName}.exe`));
  for (const [name, source] of Object.entries(ASSETS)) {
    cpSync(join(ICONS, source), join(content, 'Assets', name));
  }
  writeFileSync(join(content, 'AppxManifest.xml'), manifest());

  // The index tells Windows which icon to use for which size.
  const makepri = sdkTool('makepri.exe');
  const index = join(FOLDER, 'priconfig.xml');
  run(makepri, ['createconfig', '/cf', index, '/dq', LANGUAGES.join('_'), '/o']);
  run(makepri, [
    'new', '/pr', content, '/cf', index, '/mn', join(content, 'AppxManifest.xml'),
    '/of', join(content, 'resources.pri'), '/o',
  ]);
  const file = join(FOLDER, `${config.productName}.msix`);
  run(sdkTool('makeappx.exe'), ['pack', '/d', content, '/p', file, '/o']);
  return { program, file };
}
