// Proves that only the version from the website contains the support notice and its link.
//
// Usage: node scripts/check-variant.mjs <variant> <program>

import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

/** Commands, link, stored file and texts of the notice. */
const TRACES = [
  'count_file',
  'silence_support',
  'open_support_page',
  'en.html#download',
  'support.json',
  'voluntary payment',
  'freiwillige Zahlung',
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
  console.log(`ok      variant ${variant}: ${found.length} of ${TRACES.length} traces of the support notice`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  checkVariant(process.argv[2], process.argv[3]);
}
