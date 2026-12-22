// What the scripts need to know about the project, and helpers to run programs.

import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

export const ROOT = join(import.meta.dirname, '..');
export const config = JSON.parse(readFileSync(join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8'));
/** Settings of the updater, only part of the version from the website. */
export const { updater } = JSON.parse(
  readFileSync(join(ROOT, 'src-tauri/tauri.direct.conf.json'), 'utf8'),
).plugins;
export const version = /^version = "(.+)"/m.exec(readFileSync(join(ROOT, 'Cargo.toml'), 'utf8'))[1];

/** Runs a program and shows its output. Fails if the program fails. */
export function run(command, args, options = {}) {
  const { status, error } = spawnSync(command, args, { cwd: ROOT, stdio: 'inherit', ...options });
  if (error) throw error;
  if (status !== 0) throw new Error(`${command} failed (${status})`);
}

/** Runs a program and returns its output. */
export function read(command, args) {
  const { status, error, stdout, stderr } = spawnSync(command, args, {
    cwd: ROOT,
    encoding: 'utf8',
    maxBuffer: 1 << 26,
  });
  if (error) throw error;
  if (status !== 0) throw new Error(`${command} failed (${status}): ${stderr}`);
  return stdout;
}

/** Only the version from the website looks for updates. */
const UPDATES = ['--features', 'updates', '--config', 'src-tauri/tauri.direct.conf.json'];

export function tauriBuild(variant, args, env = {}) {
  const options = variant === 'direct' ? [...UPDATES, ...args] : args;
  // Called without npm, which would need a shell on Windows that breaks quoted arguments.
  run(process.execPath, [join(ROOT, 'node_modules/@tauri-apps/cli/tauri.js'), 'build', ...options], {
    env: { ...process.env, ...env, APP_VARIANT: variant },
  });
}
