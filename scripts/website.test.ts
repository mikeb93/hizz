// @vitest-environment node
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from 'vitest';
import { checkUpdates, fill, parseContact } from './website.mjs';

const homepage = 'https://hizz.mike-sommer.de/';
const contact = { name: 'Jane Doe', street: 'Street 1', city: '12345 City', mail: 'jane@example.com' };

test('fills in values and escapes them', () => {
  expect(fill('<b>{{a}}</b> {{b.c}} {{a}}', { a: '<&">', 'b.c': '2' })).toBe(
    '<b>&#60;&#38;&#34;&#62;</b> 2 &#60;&#38;&#34;&#62;',
  );
  expect(() => fill('{{missing}}', {})).toThrow('missing');
  expect(() => fill('{{toString}}', {})).toThrow('toString');
});

test('every placeholder on the website has a value', () => {
  const systems = ['macos', 'windows', 'linux'].flatMap((name) => [`${name}.size`, `${name}.sha256`]);
  const names = ['version', ...Object.keys(contact), ...systems];
  const values = Object.fromEntries(names.map((name) => [name, 'x']));
  const folder = join(import.meta.dirname, '../website');
  const pages = readdirSync(folder).filter((name) => name.endsWith('.html'));
  expect(pages.length).toBeGreaterThan(0);
  for (const page of pages) {
    expect(fill(readFileSync(join(folder, page), 'utf8'), values), page).not.toMatch(/\{\{|\}\}/);
  }
});

test('refuses incomplete contact details without repeating them', () => {
  expect(parseContact(JSON.stringify({ ...contact, other: 1 }))).toEqual(contact);
  expect(() => parseContact(undefined)).toThrow('missing');
  expect(() => parseContact('')).toThrow('missing');
  expect(() => parseContact(JSON.stringify({ ...contact, city: ' ' }))).toThrow(/^"city" is missing in/);
  const broken = JSON.stringify(contact).slice(1);
  expect(() => parseContact(broken)).toThrow(/^WEBSITE_CONTACT is missing or not valid JSON$/);
});

test('refuses updates that the app would not install', () => {
  const read = () => Buffer.from('content');
  const linux = { url: homepage, signature: '' };
  const check = (version: string, platforms: Record<string, { url: string; signature: string }>) =>
    checkUpdates({ version, platforms }, '1.2.3', read);

  expect(() => check('1.2.3', { 'linux-x86_64': linux })).not.toThrow();
  expect(() => check('1.2.2', { 'linux-x86_64': linux })).toThrow('1.2.2');
  expect(() => check('1.2.3', { 'darwin-aarch64': linux })).toThrow('darwin-aarch64');
  expect(() => check('1.2.3', { 'windows-x86_64': { url: 'https://example.com/a', signature: '' } })).toThrow(
    'example.com',
  );
  expect(() => check('1.2.3', { 'windows-x86_64': { url: `${homepage}updates/a`, signature: '' } })).toThrow();
});
