import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { mockIPC, clearMocks } from '@tauri-apps/api/mocks';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import App from './App.svelte';
import { DEFAULT_SETTINGS, type BackendEvent } from './lib/backend';

const calls: string[] = [];
let lastArgs: unknown;
let send: (event: BackendEvent) => Promise<void>;

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  calls.length = 0;
  mockIPC((command, args) => {
    calls.push(command);
    lastArgs = args;
    if (command === 'connect') {
      const { channel } = args as { channel: { onmessage: (event: BackendEvent) => void } };
      send = async (event) => {
        channel.onmessage(event);
        await tick();
      };
    }
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.unstubAllGlobals();
});

const opened: BackendEvent = {
  type: 'opened',
  id: 1,
  file: 1,
  name: 'song.flac',
  ignoredFiles: 0,
  container: 'FLAC',
  codec: 'FLAC',
  sampleRate: 44100,
  channels: 2,
  bitsPerSample: 16,
  expectedSeconds: 200,
};

test('starts empty and opens the file dialog', () => {
  render(App);
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe(__APP_NAME__);
  screen.getByRole('button', { name: 'Open…' }).click();
  expect(calls).toEqual(['connect', 'choose_file']);
});

test('shows file details, one plot per channel and progress', async () => {
  render(App);
  await send(opened);
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('song.flac');
  expect(screen.getByText('FLAC · 44.1 kHz · 16 bit · stereo · 3:20')).toBeTruthy();
  expect(screen.getAllByRole('img')).toHaveLength(2);

  await send({ type: 'progress', id: 1, seconds: 50 });
  expect(screen.getByRole('status').textContent).toBe('Analysing, 25 %');
  await send({ type: 'finished', id: 1, seconds: 180, skippedPackets: 0, bitsPerSecond: 900400 });
  expect(screen.getByRole('status').textContent).toBe('Done');
  expect(screen.getByText('FLAC · 44.1 kHz · 16 bit · 900 kbit/s · stereo · 3:00')).toBeTruthy();
});

test('ignores messages of an outdated analysis', async () => {
  render(App);
  await send({ ...opened, id: 2 });
  await send({ type: 'progress', id: 1, seconds: 100 });
  expect(screen.getByRole('status').textContent).toBe('Analysing, 0 %');
});

test('explains why a file could not be opened', async () => {
  render(App);
  await send({ type: 'failed', id: 1, name: 'text.wav', reason: 'unsupported', format: 'WavPack' });
  const alert = screen.getByRole('alert');
  expect(alert.textContent).toContain('text.wav');
  expect(alert.textContent).toContain('not supported: WavPack');
  expect(alert.textContent).toContain('AAC-LC');
});

test('says so when only one of several files was opened', async () => {
  render(App);
  await send({ ...opened, container: 'MP4', codec: 'AAC', bitsPerSample: null, ignoredFiles: 2 });
  expect(screen.getByText('Only the first of 3 files was opened.')).toBeTruthy();
  expect(screen.getByText('MP4 AAC · 44.1 kHz · stereo · 3:20')).toBeTruthy();
});

test('changes the analysis and the visible channels', async () => {
  render(App);
  await send(opened);
  await fireEvent.change(screen.getByLabelText('FFT size'), { target: { value: '8192' } });
  expect(calls.at(-1)).toBe('save_settings');
  expect(lastArgs).toEqual({ settings: { ...DEFAULT_SETTINGS, fftSize: 8192 } });

  await fireEvent.change(screen.getByLabelText('Channel'), { target: { value: 'average' } });
  expect(screen.getAllByRole('img')).toHaveLength(1);
  // The same file keeps the choice, another one starts afresh.
  await send({ ...opened, id: 2 });
  expect(screen.getAllByRole('img')).toHaveLength(1);
  await send({ ...opened, id: 3, file: 3 });
  expect(screen.getAllByRole('img')).toHaveLength(2);
});
