import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC, clearMocks } from '@tauri-apps/api/mocks';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import App from './App.svelte';
import { DEFAULT_SETTINGS, type BackendEvent, type Settings, type ViewRequest } from './lib/backend';

/** Size of every element, because jsdom has no layout. */
const SIZE = 500;

let calls: { command: string; args: unknown }[];
let stored: Settings;
let systemLanguage: string;
let send: (event: BackendEvent) => Promise<void>;

const callsOf = (command: string) => calls.filter((call) => call.command === command);
const lastSettings = () => (callsOf('save_settings').at(-1)?.args as { settings: Settings }).settings;
const lastView = () =>
  callsOf('render_view')
    .map((call) => (call.args as { request: ViewRequest }).request)
    .filter((request) => request.channel !== null)
    .at(-1);

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly callback: ResizeObserverCallback) {}
      observe(target: Element) {
        const contentRect = { width: SIZE, height: SIZE } as DOMRectReadOnly;
        const entry = { target, contentRect } as unknown as ResizeObserverEntry;
        this.callback([entry], this as unknown as ResizeObserver);
      }
      unobserve() {}
      disconnect() {}
    },
  );
  vi.stubGlobal('ImageData', class {});
  vi.stubGlobal('matchMedia', () => ({ matches: true, addEventListener() {}, removeEventListener() {} }));
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(SIZE);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(SIZE);
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue(
    new DOMRect(0, 0, SIZE, SIZE),
  );
  HTMLElement.prototype.setPointerCapture = () => {};
  HTMLCanvasElement.prototype.getContext = () => null;

  calls = [];
  stored = DEFAULT_SETTINGS;
  systemLanguage = 'en-GB';
  mockIPC((command, args) => {
    calls.push({ command, args });
    if (command === 'start') return { settings: stored, systemLanguage };
    if (command === 'render_view') return new ArrayBuffer(1024);
    if (command === 'probe_point') return -12.34;
    if (command === 'connect') {
      const { channel } = args as { channel: { onmessage: (event: BackendEvent) => void } };
      send = async (event) => {
        channel.onmessage(event);
        await tick();
      };
    }
    return undefined;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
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
const finished: BackendEvent = {
  type: 'finished',
  id: 1,
  seconds: 200,
  skippedPackets: 0,
  bitsPerSecond: 900400,
};

async function start(...events: BackendEvent[]) {
  render(App);
  await waitFor(() => expect(callsOf('connect')).toHaveLength(1));
  for (const event of events) await send(event);
}

const plot = () => screen.getByRole('application');
const readings = () =>
  [...document.querySelectorAll('footer dd')].map((entry) =>
    [...entry.children].map((part) => part.textContent).join(' '),
  );

test('starts empty and opens the file dialog', async () => {
  await start();
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe(__APP_NAME__);
  // The options appear with the first file.
  expect(document.querySelector('aside')).toBeNull();
  screen.getAllByRole('button', { name: 'Open…' })[0]?.click();
  expect(callsOf('choose_file')).toHaveLength(1);
});

test('shows file details, one plot per channel and progress', async () => {
  await start(opened);
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('song.flac');
  expect(screen.getByText('FLAC · 44.1 kHz · 16 bit · stereo · 3:20')).toBeTruthy();
  expect(screen.getAllByRole('img')).toHaveLength(2);

  await send({ type: 'progress', id: 1, seconds: 50 });
  expect(screen.getByRole('progressbar').getAttribute('value')).toBe('25');
  expect(screen.getByLabelText(/Analysing, 25 %/)).toBeTruthy();
  await send({ ...finished, seconds: 180 });
  expect(screen.queryByRole('progressbar')).toBeNull();
  expect(screen.getByText('FLAC · 44.1 kHz · 16 bit · stereo · 900 kbit/s · 3:00')).toBeTruthy();
});

test('ignores messages of an outdated analysis', async () => {
  await start({ ...opened, id: 2 }, { type: 'progress', id: 1, seconds: 100 });
  expect(screen.getByLabelText(/Analysing, 0 %/)).toBeTruthy();
});

test('explains why a file could not be opened', async () => {
  const failed = { type: 'failed', id: 1, name: 'text.wav' } as const;
  await start({ ...failed, reason: 'unsupported', format: 'WavPack', detail: 'no decoder' });
  const alert = screen.getByRole('alert');
  for (const part of ['text.wav', 'not supported: WavPack', 'AAC-LC', 'no decoder']) {
    expect(alert.textContent).toContain(part);
  }
});

test('mentions ignored files and damaged parts', async () => {
  await start(
    { ...opened, container: 'MP4', codec: 'AAC', bitsPerSample: null, ignoredFiles: 2 },
    { ...finished, skippedPackets: 3 },
  );
  expect(screen.getByText('Only the first of 3 files was opened.')).toBeTruthy();
  expect(screen.getByText('Damaged parts are missing or shown as silence.')).toBeTruthy();
  expect(screen.getByText(/^MP4 AAC · 44.1 kHz · stereo/)).toBeTruthy();
});

test('changes, stores and resets the options', async () => {
  stored = { ...DEFAULT_SETTINGS, theme: 'light', level: [-90, -10] };
  await start(opened, finished);
  expect(document.documentElement.dataset.theme).toBe('light');

  await fireEvent.change(screen.getByLabelText('FFT size'), { target: { value: '8192' } });
  await fireEvent.click(screen.getByLabelText('Viridis'));
  await fireEvent.click(screen.getByLabelText('Log'));
  await fireEvent.change(screen.getByLabelText('Channel'), { target: { value: 'average' } });
  expect(lastSettings()).toEqual({
    ...stored,
    fftSize: 8192,
    colormap: 'viridis',
    scale: 'logarithmic',
    channel: 'average',
  });
  await waitFor(() => {
    const request = callsOf('render_view').at(-1)?.args as { request: ViewRequest };
    expect(request.request).toMatchObject({
      channel: null,
      colormap: 'viridis',
      scale: 'logarithmic',
      frequency: [20, 22050],
      level: [-90, -10],
    });
  });

  await fireEvent.click(screen.getByRole('button', { name: 'Reset' }));
  // Theme and language are not part of the analysis and the view.
  expect(lastSettings()).toEqual({ ...DEFAULT_SETTINGS, theme: 'light' });
});

test('forgets a single channel with the next file', async () => {
  await start(opened);
  await fireEvent.change(screen.getByLabelText('Channel'), { target: { value: '1' } });
  expect(screen.getAllByRole('img').map((image) => image.ariaLabel)).toEqual([
    'Spectrogram of song.flac, Right',
  ]);
  await send({ ...opened, id: 2 });
  expect(screen.getAllByRole('img')).toHaveLength(1);
  await send({ ...opened, id: 3, file: 3 });
  expect(screen.getAllByRole('img')).toHaveLength(2);
});

test('changes the level range by keyboard and pointer', async () => {
  await start(opened);
  const [darkest, brightest] = screen.getAllByRole('slider') as [HTMLElement, HTMLElement];
  await fireEvent.keyDown(darkest, { key: 'ArrowUp' });
  await fireEvent.keyDown(brightest, { key: 'PageDown' });
  expect(lastSettings().level).toEqual([-109, -10]);
  // The handles keep their order.
  await fireEvent.keyDown(darkest, { key: 'End' });
  expect(lastSettings().level).toEqual([-15, -10]);

  const track = darkest.parentElement as HTMLElement;
  await fireEvent.pointerDown(track, { button: 0, clientY: SIZE / 2 });
  await fireEvent.pointerMove(track, { clientY: SIZE });
  // Nothing is stored until the handle is released.
  expect(lastSettings().level).toEqual([-15, -10]);
  await fireEvent.pointerUp(track);
  expect(lastSettings().level).toEqual([-160, -10]);
});

test('zooms and moves the section with the mouse', async () => {
  await start(opened, finished);
  expect(screen.queryByRole('button', { name: 'Show all' })).toBeNull();
  await fireEvent.wheel(plot(), { deltaY: -200, clientX: 0 });
  const [from, to] = lastView()?.time ?? [];
  expect(from).toBe(0);
  expect(to).toBeCloseTo(200 * Math.exp(-0.8));

  await fireEvent.pointerDown(plot(), { button: 0, clientX: 300, clientY: 100 });
  await fireEvent.pointerMove(plot(), { clientX: 200, clientY: 100 });
  await fireEvent.pointerUp(plot(), { clientX: 200, clientY: 100 });
  await waitFor(() => expect(lastView()?.time[0]).toBeCloseTo((to ?? 0) / 5));
  // Moving the section does not leave a point behind.
  expect(readings()).toHaveLength(1);

  await fireEvent.wheel(plot(), { deltaY: -200, shiftKey: true, clientY: 0 });
  await waitFor(() => expect(lastView()?.frequency[1]).toBeCloseTo(22050));
  expect(lastView()?.frequency[0]).toBeGreaterThan(10000);

  await fireEvent.click(screen.getByRole('button', { name: 'Show all' }));
  await waitFor(() => expect(lastView()).toMatchObject({ time: [0, 200], frequency: [0, 22050] }));
});

test('can be used by keyboard alone', async () => {
  await start(opened, finished);
  await fireEvent.keyDown(plot(), { key: 'ArrowRight' });
  await fireEvent.keyDown(plot(), { key: 'ArrowRight' });
  await waitFor(() => expect(readings()).toEqual(['1:42.0 11.03 kHz −12.3 dBFS']));
  await fireEvent.keyDown(plot(), { key: 'Enter' });
  await waitFor(() => expect(readings()).toHaveLength(2));
  await fireEvent.keyDown(plot(), { key: '+' });
  await waitFor(() => expect(lastView()?.time[1]).toBeLessThan(200));
  await fireEvent.keyDown(plot(), { key: 'ArrowUp', shiftKey: true });
  await waitFor(() => expect(lastView()?.frequency[1]).toBeLessThan(22050));
  const before = lastView()?.time[0] ?? 0;
  await fireEvent.keyDown(plot(), { key: 'ArrowRight', altKey: true });
  await waitFor(() => expect(lastView()?.time[0]).toBeGreaterThan(before));
  await fireEvent.keyDown(plot(), { key: '0' });
  await waitFor(() => expect(lastView()?.time).toEqual([0, 200]));
  await fireEvent.keyDown(plot(), { key: 'Escape' });
  expect(readings()).toHaveLength(1);
});

test('keeps two points and shows their difference', async () => {
  await start(opened, finished);
  const click = async (clientX: number, clientY: number, count: number) => {
    const at = { button: 0, clientX, clientY };
    await fireEvent.pointerDown(plot(), at);
    await fireEvent.pointerUp(plot(), at);
    await waitFor(() => expect(readings()).toHaveLength(count));
  };
  expect(screen.getByText('A click sets point A.')).toBeTruthy();
  await click(100, 0, 2);
  expect(screen.getByText(/sets point B/)).toBeTruthy();
  await click(200, 0, 4);
  expect(readings()[1]).toBe('0:40.0 22.05 kHz −12.3 dBFS');
  expect(readings()[3]).toBe('+40.0 s 0 Hz 0.0 dB');
  // The third point starts again.
  await click(300, 0, 2);
  await fireEvent.click(screen.getByRole('button', { name: 'Remove points' }));
  expect(readings()).toHaveLength(1);
});

test('finds the frequency under the pointer right after the layout has changed', async () => {
  await start(opened, finished);
  // The plot is already twice as high, but the size observer has not reported it yet.
  const rect = new DOMRect(0, 0, SIZE, 2 * SIZE);
  vi.mocked(HTMLElement.prototype.getBoundingClientRect).mockReturnValue(rect);
  const channels = document.querySelectorAll('.channel').length;
  await fireEvent.pointerMove(plot(), { clientX: 0, clientY: SIZE / channels });
  await waitFor(() => expect(readings()[0]).toMatch(/ 1[01]\.\d+ kHz /));
});

test('speaks German if the system or the setting says so', async () => {
  systemLanguage = 'de-AT';
  await start(opened, finished);
  expect(document.documentElement.lang).toBe('de');
  expect(screen.getByText('FLAC · 44,1 kHz · 16 Bit · Stereo · 900 kbit/s · 3:20')).toBeTruthy();
  await fireEvent.keyDown(plot(), { key: 'ArrowRight' });
  await waitFor(() => expect(readings()).toEqual(['1:40,0 11,03 kHz −12,3 dBFS']));
  await fireEvent.change(screen.getByLabelText('Sprache'), { target: { value: 'en' } });
  expect(screen.getByRole('button', { name: 'Open…' })).toBeTruthy();
});

test('uses the usual shortcuts', async () => {
  await start(opened, finished);
  await fireEvent.keyDown(window, { key: 'e', ctrlKey: true });
  expect(screen.getByRole('button', { name: 'Save image…' })).toBeTruthy();
  await fireEvent.keyDown(window, { key: ',', ctrlKey: true });
  expect(screen.getByLabelText('FFT size')).toBeTruthy();
  await fireEvent.keyDown(window, { key: 'o', ctrlKey: true });
  expect(callsOf('choose_file')).toHaveLength(1);
  await fireEvent.keyDown(window, { key: 'q', ctrlKey: true });
  expect(callsOf('quit')).toHaveLength(1);
});

test('follows the menu bar', async () => {
  await start();
  const choose = (item: string) => send({ type: 'menu', item });
  // Without a file these do nothing.
  for (const item of ['export', 'zoomIn', 'showAll']) await choose(item);
  expect(document.querySelector('aside')).toBeNull();
  await choose('open');
  expect(callsOf('choose_file')).toHaveLength(1);

  await send(opened);
  await send(finished);
  await choose('zoomIn');
  await waitFor(() => expect(lastView()?.time).toEqual([20, 180]));
  await choose('showAll');
  await waitFor(() => expect(lastView()?.time).toEqual([0, 200]));
  await choose('export');
  expect(screen.getByRole('button', { name: 'Save image…' })).toBeTruthy();
  await choose('settings');
  expect(screen.getByLabelText('FFT size')).toBeTruthy();
});

test('explains FFT size and window', async () => {
  await start(opened);
  const button = screen.getByRole('button', { name: 'What does the FFT size do?' });
  expect(button.ariaExpanded ?? button.getAttribute('aria-expanded')).toBe('false');
  const text = document.getElementById(button.getAttribute('aria-controls') ?? '');
  expect(text?.hidden).toBe(true);
  await fireEvent.click(button);
  expect(text?.hidden).toBe(false);
  // 4096 samples at 44.1 kHz.
  expect(text?.textContent).toContain('lasts 92.9\u00a0ms, and frequencies are 10.8\u00a0Hz apart');
  await fireEvent.click(screen.getByRole('button', { name: 'What does the window do?' }));
  expect(screen.getByText('Blackman-Harris', { selector: 'dt' })).toBeTruthy();
});

test('shows the licences of all packages', async () => {
  await start(opened, finished);
  await fireEvent.click(screen.getByRole('button', { name: 'Open source licences' }));
  const symphonia = await screen.findByText('symphonia', {}, { timeout: 5000 });
  const details = symphonia.closest('details') as HTMLDetailsElement;
  details.open = true;
  await waitFor(() => expect(details.textContent).toContain('Mozilla Public License'));
  await fireEvent.keyDown(window, { key: 'Escape' });
  expect(plot()).toBeTruthy();
});

test('exports exactly the current view', async () => {
  const context = new Proxy(
    {},
    {
      get: (_, name) =>
        name === 'measureText'
          ? () => ({ width: 10 })
          : name === 'createLinearGradient'
            ? () => ({ addColorStop() {} })
            : () => undefined,
      set: () => true,
    },
  );
  HTMLCanvasElement.prototype.getContext = (() => context) as never;
  HTMLCanvasElement.prototype.toBlob = (done) => done(new Blob(['image']));
  Blob.prototype.arrayBuffer ??= () => Promise.resolve(new ArrayBuffer(5));
  const decode = vi.fn(() => Promise.resolve());
  vi.stubGlobal(
    'Image',
    class {
      decode = decode;
    },
  );

  await start(opened);
  await fireEvent.click(screen.getByLabelText('Magma'));
  await fireEvent.wheel(plot(), { deltaY: -200, clientX: 100 });
  await fireEvent.wheel(plot(), { deltaY: -100, shiftKey: true });
  await fireEvent.click(screen.getByRole('button', { name: 'Export…' }));
  const button = screen.getByRole<HTMLButtonElement>('button', { name: 'Save image…' });
  // Half an analysis would make a misleading image.
  expect(button.disabled).toBe(true);
  await send(finished);
  await waitFor(() => expect(lastView()?.colormap).toBe('magma'));
  const shown = lastView();

  await fireEvent.click(screen.getByLabelText('3840 × 2160'));
  await fireEvent.click(button);
  await waitFor(() => expect(callsOf('save_image')).toHaveLength(1));
  const images = callsOf('render_view')
    .map((call) => (call.args as { request: ViewRequest }).request)
    .filter((request) => request.isFinal);
  expect(images.map((request) => request.channel)).toEqual([0, 1]);
  for (const { time, frequency, scale, level, colormap, width } of images) {
    expect({ time, frequency, scale, level, colormap }).toEqual({
      time: shown?.time,
      frequency: shown?.frequency,
      scale: shown?.scale,
      level: shown?.level,
      colormap: shown?.colormap,
    });
    expect(width).toBeGreaterThan(3000);
  }

  // The icon of the watermark is part of the image until it is switched off.
  expect(decode).toHaveBeenCalledTimes(1);
  await fireEvent.click(screen.getByLabelText('Watermark with icon and name'));
  expect(callsOf('save_settings').at(-1)?.args).toMatchObject({ settings: { watermark: false } });
  await fireEvent.click(button);
  await waitFor(() => expect(callsOf('save_image')).toHaveLength(2));
  expect(decode).toHaveBeenCalledTimes(1);
});
