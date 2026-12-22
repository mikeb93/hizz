// Builds one package for distribution and checks what it contains. Nothing is published.
//
// Usage: npm run package -- <direct|mas|msstore> [--signed]
//
// direct   package for the website: DMG on macOS, installer on Windows, DEB on Linux
// mas      PKG for the Mac App Store, only on macOS
// msstore  MSIX for the Microsoft Store, only on Windows
//
// --signed uses the Apple certificates in the keychain and has the DMG notarised by Apple.
// Without it, packages are for testing only. The packages end up in target/packages.

import { cpSync, mkdirSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { checkVariant } from './check-variant.mjs';
import { buildDmg, buildStorePackage } from './package-macos.mjs';
import { buildMsix } from './package-msix.mjs';
import { MACOS_UPDATE } from './update-files.mjs';
import { config, ROOT, tauriBuild, version } from './project.mjs';

const OUTPUT = join(ROOT, 'target/packages');

/** The only file with this ending in a folder of the bundler. */
function bundle(folder, ending) {
  const path = join(ROOT, 'target/release/bundle', folder);
  const files = readdirSync(path).filter((name) => name.includes(version) && name.endsWith(ending));
  if (files.length !== 1) throw new Error(`expected one ${ending} file in ${path}: ${files}`);
  return join(path, files[0]);
}

const BUILDS = {
  darwin: {
    direct: { name: 'macos.dmg', build: buildDmg },
    mas: { name: 'mac-app-store.pkg', build: buildStorePackage },
  },
  win32: {
    direct: {
      name: 'windows-x64-setup.exe',
      build() {
        tauriBuild('direct', ['--bundles', 'nsis']);
        return { program: 'target/release/hizz.exe', file: bundle('nsis', '-setup.exe') };
      },
    },
    msstore: { name: 'microsoft-store.msix', build: buildMsix },
  },
  linux: {
    direct: {
      name: 'linux-amd64.deb',
      build() {
        tauriBuild('direct', ['--bundles', 'deb']);
        return { program: 'target/release/hizz', file: bundle('deb', '.deb') };
      },
    },
  },
};

const [variant, ...options] = process.argv.slice(2);
const target = BUILDS[process.platform]?.[variant];
if (!target || options.some((option) => option !== '--signed')) {
  const variants = Object.keys(BUILDS[process.platform] ?? {}).join('|');
  console.error(`Usage on this system: npm run package -- <${variants}> [--signed]`);
  process.exit(1);
}
const isSigned = options.includes('--signed');
if (isSigned && process.platform !== 'darwin') {
  throw new Error('--signed is only available on macOS, the Microsoft Store signs the MSIX itself');
}

const { program, file, update } = target.build({ isSigned });
checkVariant(variant, join(ROOT, program));
mkdirSync(OUTPUT, { recursive: true });
const result = join(OUTPUT, `${config.productName}-${version}-${target.name}`);
cpSync(file, result);
// On Windows, the updater uses the installer itself.
if (update) cpSync(update, join(OUTPUT, `${config.productName}-${version}-${MACOS_UPDATE}`));
console.log(`Ready: ${result}${isSigned ? '' : ' (for testing, not signed)'}`);
