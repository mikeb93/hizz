import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { Statistics, StatisticsNotice, StatisticsOptions } from './statistics';

const month = new Date().toISOString().slice(0, 7);
let calls: [string, unknown][];
let allowed: boolean | null;
let reportFails: boolean;

beforeEach(() => {
  calls = [];
  allowed = null;
  reportFails = false;
  mockIPC((command, args) => {
    if (command === 'statistics_choice') return allowed;
    calls.push([command, args]);
    if (command === 'report_use' && reportFails) throw new Error('not counted');
    return undefined;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

const notice = () => screen.queryByRole('region', { name: 'Statistics' });

async function start() {
  const statistics = new Statistics();
  render(StatisticsNotice, { language: 'en', statistics });
  expect(notice()).toBeNull();
  await statistics.start();
  return statistics;
}

test('asks once and reports nothing without consent', async () => {
  await start();
  await screen.findByText(/counted anonymously\?/);
  expect(calls).toEqual([]);
  await fireEvent.click(screen.getByRole('button', { name: 'No' }));
  expect(notice()).toBeNull();
  expect(calls).toEqual([['allow_statistics', { allowed: false }]]);
});

test('reports the installation right after consent and at every start', async () => {
  await start();
  await fireEvent.click(await screen.findByRole('button', { name: 'Yes, count it' }));
  await waitFor(() =>
    expect(calls).toEqual([
      ['allow_statistics', { allowed: true }],
      ['report_use', { month }],
    ]),
  );
  calls = [];
  allowed = true;
  await start();
  expect(notice()).toBeNull();
  expect(calls).toEqual([['report_use', { month }]]);
});

test('says nothing if the report fails', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
  allowed = true;
  reportFails = true;
  await start();
  expect(notice()).toBeNull();
});

test('the choice can be changed in the panel', async () => {
  allowed = true;
  const statistics = await start();
  render(StatisticsOptions, { language: 'en', statistics });
  const box = screen.getByRole<HTMLInputElement>('checkbox');
  expect(box.checked).toBe(true);
  calls = [];
  await fireEvent.click(box);
  await waitFor(() => expect(calls).toEqual([['allow_statistics', { allowed: false }]]));
});
