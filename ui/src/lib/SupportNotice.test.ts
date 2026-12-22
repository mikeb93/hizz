import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, expect, test } from 'vitest';
import SupportNotice from './SupportNotice.svelte';

let calls: string[];
let isDue: boolean;
let hasBrowser: boolean;

beforeEach(() => {
  calls = [];
  isDue = true;
  hasBrowser = true;
  mockIPC((command) => {
    calls.push(command);
    if (command === 'open_download_page' && !hasBrowser) throw new Error('no browser');
    return command === 'count_file' ? isDue : undefined;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

const notice = () => screen.queryByRole('region', { name: 'Support' });

test('counts every file once and stays hidden until it is due', async () => {
  isDue = false;
  const { rerender } = render(SupportNotice, { language: 'en', file: null });
  expect(calls).toEqual([]);
  await rerender({ file: 1 });
  // The same file is analysed again with other settings.
  await rerender({ file: null });
  await rerender({ file: 1 });
  expect(calls).toEqual(['count_file']);
  expect(notice()).toBeNull();
  isDue = true;
  await rerender({ file: 2 });
  await waitFor(() => expect(notice()).toBeTruthy());
});

test('every button closes it', async () => {
  for (const [button, command] of [
    ['Support', 'open_download_page'],
    ['Later', undefined],
    ["Don't show again", 'silence_support'],
  ] as const) {
    calls = [];
    render(SupportNotice, { language: 'en', file: 1 });
    await fireEvent.click(await screen.findByRole('button', { name: button }));
    await waitFor(() => expect(notice()).toBeNull());
    expect(calls).toEqual(['count_file', command].filter(Boolean));
    cleanup();
  }
});

test('says so if the page cannot be opened', async () => {
  hasBrowser = false;
  render(SupportNotice, { language: 'de', file: 1 });
  await fireEvent.click(await screen.findByRole('button', { name: 'Unterstützen' }));
  expect(await screen.findByText('Die Seite konnte nicht geöffnet werden.')).toBeTruthy();
});
