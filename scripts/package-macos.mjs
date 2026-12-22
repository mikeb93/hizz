// Packages for macOS. Both run on Intel and Apple Silicon.

import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { config, read, ROOT, run, tauriBuild, version } from './project.mjs';

const TARGET = 'universal-apple-darwin';
const FOLDER = `target/${TARGET}/release`;
const PROGRAM = `${FOLDER}/hizz`;
const APP = `${FOLDER}/bundle/macos/${config.productName}.app`;

/** Names of certificates. Apple renamed some of them, both are still in use. */
const DEVELOPER_ID = ['Developer ID Application'];
const STORE_APP = ['Apple Distribution', '3rd Party Mac Developer Application'];
const STORE_INSTALLER = ['3rd Party Mac Developer Installer', 'Mac Installer Distribution'];

/** The certificate in the keychain whose name starts with one of the kinds. */
function certificate(kinds) {
  const names = [...read('security', ['find-identity', '-v']).matchAll(/"(.+)"/g)].map(([, name]) => name);
  const found = [...new Set(names.filter((name) => kinds.some((kind) => name.startsWith(`${kind}:`))))];
  if (found.length !== 1) {
    throw new Error(`expected one certificate "${kinds.join('" or "')}" in the keychain, found ${found.length}`);
  }
  return found[0];
}

function environment(name) {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set`);
  return value;
}

/** Path from a variable. Reports a wrong one before the long build, not after it. */
function environmentFile(name) {
  const path = environment(name);
  if (!existsSync(path)) throw new Error(`${name}: there is no file ${path}`);
  return path;
}

function build(variant, bundle, settings, args = []) {
  run('rustup', ['target', 'add', 'aarch64-apple-darwin', 'x86_64-apple-darwin']);
  // Every upload to the App Store needs a new build number.
  const bundleVersion = process.env.BUILD_NUMBER || undefined;
  const override = { bundle: { macOS: { bundleVersion, ...settings } } };
  tauriBuild(variant, ['--target', TARGET, '--bundles', bundle, '--config', JSON.stringify(override), ...args]);
  const systems = read('lipo', ['-archs', PROGRAM]).trim().split(' ').sort().join();
  if (systems !== 'arm64,x86_64') throw new Error(`the program is only built for ${systems}`);
}

/** The app in the form in which the updater expects it. */
export function archiveApp(app, file) {
  // Without this variable, tar adds files with attributes that do not belong to the app.
  const env = { ...process.env, COPYFILE_DISABLE: '1' };
  run('tar', ['-czf', file, '-C', dirname(app), basename(app)], { env });
}

/** DMG for the website, and the same app for updates. */
export function buildDmg({ isSigned }) {
  if (isSigned) {
    // With these variables, Tauri has the app checked by Apple.
    ['APPLE_API_ISSUER', 'APPLE_API_KEY'].forEach(environment);
    environmentFile('APPLE_API_KEY_PATH');
  }
  // Signed ad hoc for tests, otherwise Macs with Apple Silicon refuse to start it.
  const signingIdentity = isSigned ? certificate(DEVELOPER_ID) : '-';
  const folder = join(ROOT, FOLDER, 'bundle/dmg');
  rmSync(folder, { recursive: true, force: true });
  build('direct', 'dmg,app', { signingIdentity });
  const image = join(folder, readdirSync(folder).find((name) => name.endsWith('.dmg')));
  const mount = join(ROOT, 'target/dmg');
  const update = join(ROOT, 'target/update.app.tar.gz');
  run('hdiutil', ['attach', image, '-nobrowse', '-readonly', '-mountpoint', mount]);
  try {
    const app = join(mount, `${config.productName}.app`);
    run('codesign', ['--verify', '--deep', '--strict', app]);
    if (isSigned) {
      // The same checks as on the Mac of a user.
      run('xcrun', ['stapler', 'validate', app]);
      run('spctl', ['--assess', '--type', 'execute', '--verbose', app]);
    }
    archiveApp(app, update);
  } finally {
    run('hdiutil', ['detach', mount]);
  }
  return { program: PROGRAM, file: image, update };
}

/** Reads the provisioning profile and makes sure that it belongs to this app. */
function readProfile(path) {
  const plist = join(ROOT, 'target/profile.plist');
  run('security', ['cms', '-D', '-i', path, '-o', plist]);
  const value = (key) => read('/usr/libexec/PlistBuddy', ['-c', `Print ${key}`, plist]).trim();
  const team = value(':TeamIdentifier:0');
  const app = value(':Entitlements:com.apple.application-identifier');
  if (!app.endsWith(`.${config.identifier}`)) {
    throw new Error(`the provisioning profile is for ${app}, not for ${config.identifier}`);
  }
  return { team, app };
}

/** PKG for the Mac App Store. Without certificates it only shows that all steps work. */
export function buildStorePackage({ isSigned }) {
  const profile = isSigned ? environmentFile('APPLE_PROVISIONING_PROFILE_PATH') : undefined;
  const signer = isSigned ? certificate(STORE_APP) : '-';
  const installerSigner = isSigned ? certificate(STORE_INSTALLER) : undefined;
  mkdirSync(join(ROOT, 'target'), { recursive: true });
  const identity = profile && readProfile(profile);

  build('mas', 'app', profile ? { files: { 'embedded.provisionprofile': profile } } : {}, ['--no-sign']);
  const entitlements = join(ROOT, 'target/entitlements.plist');
  copyFileSync(join(ROOT, 'src-tauri/entitlements.mas.plist'), entitlements);
  if (identity) {
    const add = (key, value) =>
      run('/usr/libexec/PlistBuddy', ['-c', `Add :${key} string ${value}`, entitlements]);
    add('com.apple.application-identifier', identity.app);
    add('com.apple.developer.team-identifier', identity.team);
  }
  // The App Store rejects files that are marked as downloaded or that not every user can read.
  // Both happens with the profile.
  run('xattr', ['-cr', APP]);
  run('chmod', ['-R', 'a+rX', APP]);
  run('codesign', ['--force', '--sign', signer, '--options', 'runtime', '--entitlements', entitlements, APP]);
  run('codesign', ['--verify', '--deep', '--strict', APP]);

  const file = join(ROOT, FOLDER, `bundle/${config.productName}-${version}.pkg`);
  const signature = installerSigner ? ['--sign', installerSigner] : [];
  run('productbuild', [...signature, '--component', APP, '/Applications', file]);
  if (installerSigner) run('pkgutil', ['--check-signature', file]);
  return { program: PROGRAM, file };
}
