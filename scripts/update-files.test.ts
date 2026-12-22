// @vitest-environment node
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, expect, test } from 'vitest';
import { checkSignature, manifest, sign } from './update-files.mjs';

const folder = mkdtempSync(join(tmpdir(), 'update-files-'));
const file = join(folder, 'package');
const content = Buffer.from('an update');
let signature: string;

function createKey(name: string) {
  const path = join(folder, name);
  const tauri = join(import.meta.dirname, '../node_modules/@tauri-apps/cli/tauri.js');
  execFileSync(process.execPath, [tauri, 'signer', 'generate', '--ci', '-p', 'test', '-w', path]);
  return { key: readFileSync(path, 'utf8'), pubkey: readFileSync(`${path}.pub`, 'utf8') };
}
let ours: ReturnType<typeof createKey>;
let foreign: ReturnType<typeof createKey>;

beforeAll(() => {
  ours = createKey('ours');
  foreign = createKey('foreign');
  writeFileSync(file, content);
  signature = sign(file, '1.2.3', {
    TAURI_SIGNING_PRIVATE_KEY: ours.key,
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: 'test',
  });
});
afterAll(() => rmSync(folder, { recursive: true }));

test('a signature belongs to one file, one key and one version', () => {
  expect(checkSignature(content, signature, ours.pubkey)).toBe('1.2.3');
  expect(() => checkSignature(content, signature, foreign.pubkey)).toThrow('different key');
  expect(() => checkSignature(Buffer.from('changed'), signature, ours.pubkey)).toThrow('not valid');
  const forged = Buffer.from(signature, 'base64').toString().replace('1.2.3', '9.9.9');
  const encoded = Buffer.from(forged).toString('base64');
  expect(() => checkSignature(content, encoded, ours.pubkey)).toThrow('not valid');
  expect(() => checkSignature(content, signature, '')).toThrow('unknown format');
});

test('both kinds of Mac get the same file, Linux only the page', () => {
  const macos = { url: 'https://example.com/mac', signature: 'm' };
  const windows = { url: 'https://example.com/windows', signature: 'w' };
  const { version, platforms } = manifest('1.2.3', { macos, windows, linux: 'https://example.com/' });
  expect(version).toBe('1.2.3');
  expect(platforms).toEqual({
    'darwin-aarch64': macos,
    'darwin-x86_64': macos,
    'windows-x86_64': windows,
    'linux-x86_64': { url: 'https://example.com/', signature: '' },
  });
});
