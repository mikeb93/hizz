import { cleanup, render, screen } from '@testing-library/svelte';
import { mockIPC, clearMocks } from '@tauri-apps/api/mocks';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import App from './App.svelte';
import type { BackendEvent } from './lib/backend';

const calls: string[] = [];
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
  name: 'song.flac',
  codec: 'flac',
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
  await send({ type: 'finished', id: 1, seconds: 180, skippedPackets: 0 });
  expect(screen.getByRole('status').textContent).toBe('Done');
  expect(screen.getByText('FLAC · 44.1 kHz · 16 bit · stereo · 3:00')).toBeTruthy();
});

test('ignores messages of an outdated analysis', async () => {
  render(App);
  await send({ ...opened, id: 2 });
  await send({ type: 'progress', id: 1, seconds: 100 });
  expect(screen.getByRole('status').textContent).toBe('Analysing, 0 %');
});

test('explains why a file could not be opened', async () => {
  render(App);
  await send({ type: 'failed', id: 1, name: 'text.wav', reason: 'unsupported' });
  const alert = screen.getByRole('alert');
  expect(alert.textContent).toContain('text.wav');
  expect(alert.textContent).toContain('not supported');
});
