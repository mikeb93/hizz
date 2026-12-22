// Stops a release that is not ready. Runs before the packages are built.
//
// Usage: npm run check:release [-- <tag>]

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { config, ROOT, updater, version } from './project.mjs';
import { releaseNotes } from './release-notes.mjs';

const tag = process.argv[2];
const problems = [];

if (tag && tag !== `v${version}`) {
  problems.push(`the tag ${tag} does not match version ${version} in Cargo.toml`);
}
const npmVersion = JSON.parse(readFileSync(join(ROOT, 'package.json'), 'utf8')).version;
if (npmVersion !== version) {
  problems.push(`package.json has version ${npmVersion}, Cargo.toml has ${version}`);
}
if (!releaseNotes(readFileSync(join(ROOT, 'CHANGELOG.md'), 'utf8'), version)) {
  problems.push(`CHANGELOG.md does not describe version ${version}`);
}
const { homepage } = config.bundle;
const { protocol, pathname } = new URL(homepage);
// The support notice in the app leads there, so publish the website before the release.
const load = async (page) => {
  const answer = await fetch(page, { signal: AbortSignal.timeout(15_000) }).catch(() => null);
  return answer?.ok ? answer.text() : null;
};
// The host answers with the start page instead of an error if a page does not exist.
const german = await load(homepage);
const english = await load(`${homepage}en.html`);
// Only a warning, because the website needs the packages before it can go online.
if (german === null || english === null || english === german) {
  console.log(`::warning::${homepage} or its page en.html is not online yet`);
}
// The app adds the part of the page to the address.
if (protocol !== 'https:' || !pathname.endsWith('/')) {
  problems.push('"homepage" has to start with https:// and end with /');
}

if (updater.endpoints.join() !== `${homepage}updates/latest.json`) {
  problems.push('the address for updates in tauri.direct.conf.json does not belong to "homepage"');
}
// Without it, the app refuses every update, also the one that would repair this.
if (!updater.pubkey) problems.push('"pubkey" is missing in tauri.direct.conf.json');

for (const problem of problems) console.error(`error   ${problem}`);
if (problems.length > 0) process.exit(1);
console.log(`ok      version ${version} is ready to be built`);
