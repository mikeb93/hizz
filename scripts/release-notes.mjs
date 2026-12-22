// Prints the notes for a release: what CHANGELOG.md says about the current version.
//
// Usage: node scripts/release-notes.mjs

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ROOT, version } from './project.mjs';

/** The part of the changelog about one version, without its headline. Empty if there is none. */
export function releaseNotes(changelog, forVersion) {
  const parts = changelog.replaceAll('\r', '').split(/^## /m).slice(1);
  const part = parts.find((text) => text.split(/\s/, 1)[0] === forVersion);
  return part?.slice(part.indexOf('\n')).trim() ?? '';
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const notes = releaseNotes(readFileSync(join(ROOT, 'CHANGELOG.md'), 'utf8'), version);
  if (!notes) throw new Error(`CHANGELOG.md does not describe version ${version}`);
  console.log(notes);
}
