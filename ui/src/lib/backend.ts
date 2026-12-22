// Typed access to the Rust side. File paths never pass through here.

import { Channel, invoke } from '@tauri-apps/api/core';

export type FailureReason =
  | 'notFound'
  | 'permissionDenied'
  | 'unsupported'
  | 'protected'
  | 'noAudioTrack'
  | 'damaged'
  | 'io'
  | 'internal';

export const FFT_SIZES = [512, 1024, 2048, 4096, 8192, 16384, 32768];

export type WindowName = 'hann' | 'hamming' | 'blackmanHarris';
export type FrequencyScale = 'linear' | 'logarithmic';
export type ColormapName = 'inferno' | 'magma' | 'viridis' | 'greyscale';

/** Remembered between two starts. */
export interface Settings {
  fftSize: number;
  window: WindowName;
  channel: 'all' | 'average';
  scale: FrequencyScale;
  colormap: ColormapName;
  /** Levels of the darkest and the brightest colour in dBFS. */
  level: [number, number];
  theme: 'system' | 'light' | 'dark';
  language: 'system' | 'en' | 'de';
  sidebar: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
  fftSize: 4096,
  window: 'hann',
  channel: 'all',
  scale: 'linear',
  colormap: 'inferno',
  level: [-110, 0],
  theme: 'system',
  language: 'system',
  sidebar: true,
};

export interface OpenedFile {
  /** Changes with every analysis. */
  id: number;
  /** Stays the same when a file is analysed again with other settings. */
  file: number;
  name: string;
  /** Number of files that were chosen as well, but not opened. */
  ignoredFiles: number;
  container: string;
  codec: string;
  sampleRate: number;
  channels: number;
  bitsPerSample: number | null;
  /** Length according to the file header, unknown for some files. */
  expectedSeconds: number | null;
}

export type BackendEvent =
  | { type: 'dragging'; active: boolean }
  | { type: 'menu'; item: string }
  | ({ type: 'opened' } & OpenedFile)
  | { type: 'progress'; id: number; seconds: number }
  | {
      type: 'finished';
      id: number;
      seconds: number;
      skippedPackets: number;
      bitsPerSecond: number;
    }
  | { type: 'refined'; id: number }
  | ({ type: 'failed'; id: number } & Failure);

export interface Failure {
  name: string;
  reason: FailureReason;
  /** Name of an unsupported format, if it was recognised. */
  format: string | null;
  /** Description for support requests, in English. */
  detail: string;
}

export interface ViewRequest {
  id: number;
  /** `null` is the average of all channels. */
  channel: number | null;
  width: number;
  height: number;
  time: [number, number];
  /** Must not start at 0 on a logarithmic scale. */
  frequency: [number, number];
  scale: FrequencyScale;
  level: [number, number];
  colormap: ColormapName;
  /** Waits for the full resolution, for exported images. */
  isFinal?: boolean;
}

export function connect(onEvent: (event: BackendEvent) => void): Promise<void> {
  const channel = new Channel<BackendEvent>();
  channel.onmessage = onEvent;
  return invoke('connect', { channel });
}

export function chooseFile(): Promise<void> {
  return invoke('choose_file');
}

/** What the UI needs before it can show anything. */
export function start(): Promise<{ settings: Settings; systemLanguage: string | null }> {
  return invoke('start');
}

/** Tells the menu bar of macOS whether a file is open. */
export function updateMenu(hasFile: boolean): Promise<void> {
  return invoke('update_menu', { hasFile });
}

export function quit(): Promise<void> {
  return invoke('quit');
}

/** Applies and stores the settings. A new FFT size or window starts a new analysis. */
export function saveSettings(settings: Settings): Promise<void> {
  return invoke('save_settings', { settings });
}

/** Returns an image for `decodeImage`. */
export function renderView(request: ViewRequest): Promise<ArrayBuffer> {
  return invoke('render_view', { request });
}

/** Level in dBFS at a pixel of the image that `renderView` returns for the same request. */
export function probePoint(request: ViewRequest, x: number, y: number): Promise<number | null> {
  return invoke('probe_point', { request, x, y });
}

/** Asks where to save a PNG file. Returns `false` if the user cancelled. */
export function saveImage(png: Uint8Array): Promise<boolean> {
  return invoke('save_image', png);
}

/** Copies RGBA pixels to the clipboard. */
export function copyImage(pixels: Uint8Array, width: number): Promise<void> {
  return invoke('copy_image', pixels, { headers: { width: String(width) } });
}

/** Reports the result of a test and quits. Only exists in test builds. */
export function finishTest(report: string, success: boolean): Promise<void> {
  return invoke('finish_test', { report, success });
}

/** What an update test should do, see `update-test.ts`. Only exists in test builds. */
export function testPlan(): Promise<string | null> {
  return invoke('test_plan');
}
