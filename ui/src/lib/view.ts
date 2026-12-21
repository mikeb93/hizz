import type { ColormapName, FrequencyScale, ViewRequest } from './backend';
import type { Range } from './zoom';

/** What part of a file is visible, and how. */
export interface PlotView {
  time: Range;
  frequency: Range;
  scale: FrequencyScale;
  level: Range;
  colormap: ColormapName;
}

/** Place in a spectrogram. */
export interface Position {
  /** `null` is the average of all channels. */
  channel: number | null;
  time: number;
  frequency: number;
}

export interface Reading extends Position {
  /** `null` as long as it is not known. */
  level: number | null;
}

export function requestFor(
  id: number,
  channel: number | null,
  view: PlotView,
  width: number,
  height: number,
): ViewRequest {
  const { time, frequency, scale, level, colormap } = view;
  return { id, channel, width, height, time, frequency, scale, level, colormap };
}

export function contains([from, to]: Range, value: number): boolean {
  return value >= from && value <= to;
}

/** Runs one call at a time and skips the ones that are outdated before they start. */
export function latestOnly(work: () => Promise<void>): () => Promise<void> {
  let busy = false;
  let outdated = false;
  return async () => {
    if (busy) {
      outdated = true;
      return;
    }
    busy = true;
    try {
      do {
        outdated = false;
        await work();
        // `outdated` can change while waiting, which the compiler does not see.
      } while (outdated as boolean);
    } finally {
      busy = false;
    }
  };
}
