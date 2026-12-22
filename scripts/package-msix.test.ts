import { expect, test } from 'vitest';
import { manifest } from './package-msix.mjs';

test('the manifest is complete and well-formed', () => {
  const text = manifest({
    MSIX_IDENTITY_NAME: '12345Someone.App',
    MSIX_PUBLISHER: 'CN=0000',
    MSIX_PUBLISHER_NAME: 'Someone & Co',
  });
  const xml = new DOMParser().parseFromString(text, 'application/xml');
  expect(xml.querySelector('parsererror')).toBeNull();
  const identity = xml.querySelector('Identity');
  expect(identity?.getAttribute('Name')).toBe('12345Someone.App');
  // The Store only accepts versions with a zero at the end.
  expect(identity?.getAttribute('Version')).toMatch(/^\d+\.\d+\.\d+\.0$/);
  expect(xml.querySelector('PublisherDisplayName')?.textContent).toBe('Someone & Co');
  expect(text).toContain('<uap:FileType>.flac</uap:FileType>');
  expect(text).not.toMatch(/\{[A-Z_]+\}/);
});

test('a partly set identity is an error', () => {
  expect(() => manifest({ MSIX_PUBLISHER: 'CN=0000' })).toThrow('set all of');
});
