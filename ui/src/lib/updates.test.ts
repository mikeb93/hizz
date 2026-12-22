import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { UpdateNotice, UpdateOptions, Updates } from './updates';

let calls: [string, unknown?][];
let automatic: boolean | null;
let canInstall: boolean;
/** Version the server offers, or an error. */
let offer: string | null | Error;
let installError: string | null;
/** Lets an hour pass. */
let passHour: () => void;

beforeEach(() => {
  // Only the hourly timer, because the testing library needs the others.
  const setTimer = globalThis.setInterval;
  vi.stubGlobal('setInterval', (work: () => void, delay: number) => {
    if (delay !== 3_600_000) return setTimer(work, delay);
    passHour = work;
    return 0;
  });
  calls = [];
  automatic = null;
  canInstall = true;
  offer = null;
  installError = null;
  mockIPC((command, args) => {
    const { byHand } = args as { byHand?: boolean };
    calls.push(byHand === undefined ? [command] : [command, byHand]);
    if (command === 'update_options') return { automatic, canInstall };
    if (command === 'look_for_update') {
      if (offer instanceof Error) throw offer;
      return offer;
    }
    // Tauri passes on what the command returns as its error.
    if (command === 'install_update' && installError) throw installError;
    return undefined;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const notice = () => screen.queryByRole('region', { name: 'Updates' });
const click = (name: string) => fireEvent.click(screen.getByRole('button', { name }));

async function start() {
  const updates = new Updates();
  render(UpdateNotice, { language: 'en', updates });
  expect(notice()).toBeNull();
  await updates.start();
  return updates;
}

test('asks once and makes no request without consent', async () => {
  await start();
  await screen.findByText(/once a day\?/);
  passHour();
  await click('No');
  expect(notice()).toBeNull();
  passHour();
  expect(calls).toEqual([['update_options'], ['set_automatic_updates']]);
});

test('looks for updates after consent and every hour whether a day has passed', async () => {
  await start();
  await click('Yes, once a day');
  await waitFor(() => expect(calls.at(-1)).toEqual(['look_for_update', false]));
  // No news is not worth a message.
  expect(notice()).toBeNull();
  offer = '2.0.0';
  passHour();
  await screen.findByText('Version 2.0.0 is available.');
  await click('Later');
  expect(notice()).toBeNull();
});

test('stays silent if an automatic check fails, but not if asked by hand', async () => {
  automatic = true;
  offer = new Error('no answer');
  vi.spyOn(console, 'error').mockImplementation(() => {});
  const updates = await start();
  expect(notice()).toBeNull();
  await updates.check();
  await screen.findByText(/^Looking for updates failed/);
  offer = null;
  await updates.check();
  await screen.findByText(`You have the newest version (${__APP_VERSION__}).`);
});

test('installs with one click and says why it did not work', async () => {
  automatic = true;
  offer = '2.0.0';
  const updates = await start();
  for (const [error, message] of [
    ['refused', /signature is not valid/],
    ['failed', /could not be installed/],
  ] as const) {
    installError = error;
    await updates.check();
    await fireEvent.click(await screen.findByRole('button', { name: 'Install and restart' }));
    await screen.findByText(message);
    expect(screen.getByRole('button', { name: 'Open download page' })).toBeTruthy();
  }
});

test('opens the download page where the app cannot install anything', async () => {
  automatic = true;
  canInstall = false;
  offer = '2.0.0';
  await start();
  await fireEvent.click(await screen.findByRole('button', { name: 'Open download page' }));
  await waitFor(() => expect(notice()).toBeNull());
  expect(calls.at(-1)).toEqual(['open_download_page']);
});

test('the choice can be changed in the panel', async () => {
  automatic = false;
  const updates = await start();
  render(UpdateOptions, { language: 'en', updates });
  const box = screen.getByRole<HTMLInputElement>('checkbox', { name: 'Look for updates daily' });
  expect(box.checked).toBe(false);
  await fireEvent.click(box);
  await waitFor(() => expect(calls.at(-1)).toEqual(['look_for_update', false]));
  await fireEvent.click(box);
  await waitFor(() => expect(calls.at(-1)).toEqual(['set_automatic_updates']));
  expect(updates.automatic).toBe(false);
  await click('Check for updates');
  await waitFor(() => expect(calls.at(-1)).toEqual(['look_for_update', true]));
});
