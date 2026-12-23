// Proves that only the version from the website contains the support notice, its link, the updates
// and the statistics. The last two are the only parts of the app that use the network.
//
// Usage: node scripts/check-variant.mjs <variant> [program]
//
// Without a program, it builds one for testing first.

import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { ROOT, tauriBuild } from './project.mjs';

/** Commands, links, stored files and texts of these parts. */
const TRACES = [
  'count_file',
  'silence_support',
  'open_download_page',
  'en.html#download',
  'support.json',
  'voluntary payment',
  'freiwillige Zahlung',
  'update_options',
  'set_automatic_updates',
  'look_for_update',
  'updates/latest.json',
  'updates.json',
  'tauri-plugin-updater',
  'look for a new version',
  'nach einer neuen Version',
  'statistics_choice',
  'allow_statistics',
  'report_use',
  'statistics.json',
  'hizz.mike-sommer.de/count/',
  'be counted anonymously',
  'anonym mitgezählt',
];

export function checkVariant(variant, program) {
  // The program contains the UI in compressed form, so its files are searched as well.
  const ui = fileURLToPath(new URL('../dist/', import.meta.url));
  const files = readdirSync(ui, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => `${entry.parentPath}/${entry.name}`);
  const contents = [program, ...files].map((file) => readFileSync(file));
  const found = TRACES.filter((trace) => contents.some((content) => content.includes(trace)));
  // Finding all of them where they belong shows that the search works.
  const expected = variant === 'direct' ? TRACES : [];
  if (found.join() !== expected.join()) {
    throw new Error(`variant ${variant} contains: ${found.join(', ') || 'nothing'}`);
  }
  console.log(`ok      variant ${variant}: ${found.length} of ${TRACES.length} traces of support notice, updates and statistics`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [variant, program] = process.argv.slice(2);
  if (!program) tauriBuild(variant, ['--debug', '--no-bundle']);
  const ending = process.platform === 'win32' ? '.exe' : '';
  checkVariant(variant, program ?? `${ROOT}/target/debug/hizz${ending}`);
}
