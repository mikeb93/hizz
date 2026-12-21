// Typed access to the Rust side. File paths never pass through here.

import { Channel, invoke } from '@tauri-apps/api/core';

export type FailureReason =
  | 'notFound'
  | 'permissionDenied'
  | 'unsupported'
  | 'noAudioTrack'
  | 'damaged'
  | 'io'
  | 'internal';

export interface OpenedFile {
  id: number;
  name: string;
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
  | { type: 'finished'; id: number; seconds: number; skippedPackets: number }
  | { type: 'failed'; id: number; name: string; reason: FailureReason };

export interface ViewRequest {
  id: number;
  channel: number;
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

/** Returns RGBA pixels, row by row. */
export function renderView(request: ViewRequest): Promise<ArrayBuffer> {
  return invoke('render_view', { request });
}

export function finishBenchmark(report: string): Promise<void> {
  return invoke('finish_benchmark', { report });
}
