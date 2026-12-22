// @vitest-environment node
import { expect, test } from 'vitest';
import { releaseNotes } from './release-notes.mjs';

const changelog = `# Changelog

## 1.0.1 (2027-01-10)

- Fixed

## 1.0.0

First version.

### New

- Everything
`;

test('finds the part about exactly one version', () => {
  expect(releaseNotes(changelog, '1.0.1')).toBe('- Fixed');
  expect(releaseNotes(changelog, '1.0.0')).toBe('First version.\n\n### New\n\n- Everything');
  expect(releaseNotes(changelog, '1.0')).toBe('');
  expect(releaseNotes(changelog, '2.0.0')).toBe('');
});
