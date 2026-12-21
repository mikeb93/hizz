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
}

export interface ViewRequest {
  id: number;
  /** `null` is the average of all channels. */
  channel: number | null;
  width: number;
  height: number;
  time: [number, number];
  frequency: [number, number];
  level: [number, number];
}

export function connect(onEvent: (event: BackendEvent) => void): Promise<void> {
  const channel = new Channel<BackendEvent>();
  channel.onmessage = onEvent;
  return invoke('connect', { channel });
}

export function chooseFile(): Promise<void> {
  return invoke('choose_file');
}

/** Changes the settings and analyses the open file again. */
export function setAnalysis(fftSize: number, window: WindowName): Promise<void> {
  return invoke('set_analysis', { fftSize, window });
}

/** Returns an image for `decodeImage`. */
export function renderView(request: ViewRequest): Promise<ArrayBuffer> {
  return invoke('render_view', { request });
}

export function finishBenchmark(report: string): Promise<void> {
  return invoke('finish_benchmark', { report });
}
