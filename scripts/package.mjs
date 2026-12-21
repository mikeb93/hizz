// Builds a package for testing and checks what it contains. Nothing is published.
//
// Usage: npm run package -- <direct|mas|msstore>

import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { checkVariant } from './check-variant.mjs';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const FORMATS = { darwin: 'dmg', win32: 'nsis', linux: 'deb' };

const variant = process.argv[2];
if (!['direct', 'mas', 'msstore'].includes(variant)) {
  console.error('Usage: npm run package -- <direct|mas|msstore>');
  process.exit(1);
}

const args = ['run', 'tauri', 'build', '--', '--bundles', FORMATS[process.platform]];
if (process.platform === 'darwin') {
  // Signed without a certificate, otherwise Macs with Apple Silicon refuse to start it.
  args.push('--config', JSON.stringify({ bundle: { macOS: { signingIdentity: '-' } } }));
}
const { status } = spawnSync('npm', args, {
  cwd: ROOT,
  stdio: 'inherit',
  env: { ...process.env, APP_VARIANT: variant },
  // npm is a script on Windows.
  shell: process.platform === 'win32',
});
if (status !== 0) process.exit(status ?? 1);
checkVariant(variant, `${ROOT}/target/release/hizz${process.platform === 'win32' ? '.exe' : ''}`);
