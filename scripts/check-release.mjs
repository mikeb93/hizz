// Stops a release that is not ready. Runs before the packages are built.
//
// Usage: npm run check:release [-- <tag>]

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { config, ROOT, version } from './project.mjs';

const tag = process.argv[2];
const problems = [];

if (tag && tag !== `v${version}`) {
  problems.push(`the tag ${tag} does not match version ${version} in Cargo.toml`);
}
const npmVersion = JSON.parse(readFileSync(join(ROOT, 'package.json'), 'utf8')).version;
if (npmVersion !== version) {
  problems.push(`package.json has version ${npmVersion}, Cargo.toml has ${version}`);
}
const { protocol, hostname, pathname } = new URL(config.bundle.homepage);
if (hostname === 'example.com') {
  problems.push('"homepage" in src-tauri/tauri.conf.json is still a placeholder');
}
// The app adds the part of the page to the address.
if (protocol !== 'https:' || !pathname.endsWith('/')) {
  problems.push('"homepage" has to start with https:// and end with /');
}

for (const problem of problems) console.error(`error   ${problem}`);
if (problems.length > 0) process.exit(1);
console.log(`ok      version ${version} is ready to be built`);
