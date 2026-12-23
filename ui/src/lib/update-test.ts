// Clicks through the updates and the statistics like a person would. Only part of the builds that
// scripts/test-updates.mjs creates. That script plays the server and checks the requests.

import { finishTest, testPlan } from './backend';

/** Longer than any request needs that should not be there. */
const SILENCE = 3000;
const TIMEOUT = 30_000;
/** The server first offers updates that have to be refused. */
const FORGERIES = 3;

const sleep = (milliseconds: number) => new Promise((resolve) => setTimeout(resolve, milliseconds));
const notice = () => document.querySelector('section.notice');
const text = () => notice()?.querySelector('p')?.textContent ?? '';

async function until(what: string, check: () => boolean) {
  const start = performance.now();
  while (!check()) {
    if (performance.now() - start > TIMEOUT) throw new Error(`timeout: ${what}, notice: ${text()}`);
    await sleep(20);
  }
}

function click(name: RegExp) {
  const buttons = [...document.querySelectorAll<HTMLButtonElement>('button')];
  const button = buttons.find((button) => name.test(button.textContent));
  if (!button) throw new Error(`missing button: ${String(name)}`);
  button.click();
}

const STATISTICS = /counted anonymously|anonym mitgezählt/;

/** Declines updates, which brings up the question about the statistics. */
async function declineUpdates() {
  await until('question', () => /look for a new version|nach einer neuen Version/.test(text()));
  await sleep(SILENCE);
  click(/^\s*(No|Nein)\s*$/);
  await until('question about statistics', () => STATISTICS.test(text()));
  await sleep(SILENCE);
}

const plans: Record<string, () => Promise<void>> = {
  async decline() {
    await declineUpdates();
    click(/^\s*(No|Nein)\s*$/);
    await until('no notice', () => !notice());
    await sleep(SILENCE);
  },
  async count() {
    await declineUpdates();
    click(/^\s*(Yes, count|Ja, mitzählen)/);
    await until('no notice', () => !notice());
    await sleep(SILENCE);
  },
  async decided() {
    await sleep(SILENCE);
    if (notice()) throw new Error(`asked again: ${text()}`);
  },
  async announce() {
    await until('question', () => notice() !== null);
    click(/^\s*(Yes|Ja),/);
    await until('new version', () => /0\.0\.2/.test(text()));
    // Checks that the button is there without opening a browser.
    if (!/download page|Download-Seite/.test(notice()?.textContent ?? '')) {
      throw new Error('no way to the download page');
    }
  },
  async install() {
    await until('question', () => notice() !== null);
    click(/^\s*(Yes|Ja),/);
    for (let count = 0; count < FORGERIES; count += 1) {
      await until('new version', () => /is available|ist verfügbar/.test(text()));
      click(/^\s*(Install and restart|Installieren und neu starten)/);
      await until('refusal', () => /refused|abgelehnt/.test(text()));
      if (!document.querySelector('aside')) click(/^\s*(Display|Darstellung)/);
      await until('panel', () => document.querySelector('aside') !== null);
      click(/^\s*(Check for updates|Nach Updates suchen)/);
    }
    await until('new version', () => /is available|ist verfügbar/.test(text()));
    click(/^\s*(Install and restart|Installieren und neu starten)/);
    // The app restarts and never gets here.
    await until('restart', () => false);
  },
};

export async function testUpdates() {
  const name = await testPlan();
  const plan = name === null ? undefined : plans[name];
  if (!plan) return;
  try {
    await plan();
    await finishTest(`ok      ${name}`, true);
  } catch (error) {
    await finishTest(`FAILED  ${name}: ${String(error)}`, false);
  }
}
