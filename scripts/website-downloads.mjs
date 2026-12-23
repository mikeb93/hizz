// Prints the SQL that creates all tables of website/_worker.js and stores how often the packages
// were downloaded from GitHub.
//
// Usage: gh api --paginate --slurp repos/<owner>/<name>/releases | node scripts/website-downloads.mjs
//
// GitHub only has a total per file. The last total of every month is kept, website/_worker.js
// calculates the months from it.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const ENDINGS = { macos: '-macos.dmg', windows: '-windows-x64-setup.exe', linux: '-linux-amd64.deb' };

export const TABLES = `CREATE TABLE IF NOT EXISTS website_downloads (
  month TEXT NOT NULL, system TEXT NOT NULL, count INTEGER NOT NULL, PRIMARY KEY (month, system));
CREATE TABLE IF NOT EXISTS github_downloads (
  month TEXT NOT NULL, system TEXT NOT NULL, total INTEGER NOT NULL, checked TEXT NOT NULL,
  PRIMARY KEY (month, system));
CREATE TABLE IF NOT EXISTS app_reports (
  month TEXT NOT NULL, kind TEXT NOT NULL, system TEXT NOT NULL, count INTEGER NOT NULL,
  PRIMARY KEY (month, kind, system));`;

/**
 * Adds up the downloads of all releases. website.yml loads every file of a release when it
 * publishes the website, which GitHub counts as well. Only website.yml needs the archive with the
 * updates, so its downloads are subtracted.
 */
export function countPackages(releases) {
  const totals = { macos: 0, windows: 0, linux: 0 };
  for (const { assets } of releases) {
    const own = assets.find(({ name }) => name.startsWith('website-updates-'))?.download_count ?? 0;
    for (const [system, ending] of Object.entries(ENDINGS)) {
      const file = assets.find(({ name }) => name.endsWith(ending));
      if (file) totals[system] += Math.max(0, file.download_count - own);
    }
  }
  return totals;
}

export function createSql(releases, now) {
  const day = now.toISOString().slice(0, 10);
  const rows = Object.entries(countPackages(releases)).map(
    ([system, total]) => `('${day.slice(0, 7)}', '${system}', ${Number(total)}, '${day}')`,
  );
  return `${TABLES}
INSERT INTO github_downloads (month, system, total, checked) VALUES ${rows.join(', ')}
ON CONFLICT (month, system) DO UPDATE SET total = excluded.total, checked = excluded.checked;`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const pages = JSON.parse(readFileSync(0, 'utf8'));
  console.log(createSql(pages.flat(), new Date()));
}
