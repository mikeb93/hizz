import { frequencyAt, frequencyPosition } from './axes';
import type { FrequencyScale } from './backend';

/** Start and end, in seconds or Hz. */
export type Range = [number, number];

/** Shortest visible time, a few samples of a usual file. */
const SHORTEST_TIME = 0.0005;
/** Smallest visible part of the frequency axis. */
const SMALLEST_PART = 0.005;
/** A logarithmic axis cannot start at 0. This is where hearing begins. */
const LOWEST_FREQUENCY = 20;

/** Moves a range so that it lies between 0 and `end`. */
function fit(from: number, length: number, end: number): Range {
  const start = Math.min(Math.max(0, from), Math.max(0, end - length));
  return [start, start + length];
}

/**
 * Scales a range between 0 and `end`. The value at `position` (0 to 1) stays
 * where it is. Factors below 1 zoom in.
 */
export function zoomBy(
  [from, to]: Range,
  factor: number,
  position: number,
  end: number,
  shortest = SHORTEST_TIME,
): Range {
  const length = Math.min(Math.max((to - from) * factor, shortest), end);
  const anchor = from + (to - from) * position;
  return fit(anchor - length * position, length, end);
}

/** Moves a range by a part of its length. */
export function panBy([from, to]: Range, part: number, end: number): Range {
  const length = to - from;
  return fit(from + length * part, length, end);
}

/** The complete frequency axis of a file. */
export function fullFrequency(sampleRate: number, scale: FrequencyScale): Range {
  const highest = sampleRate / 2;
  return [scale === 'linear' ? 0 : Math.min(LOWEST_FREQUENCY, highest / 100), highest];
}

/** Changes the visible frequencies as parts of the axis, so it feels the same on both scales. */
function onAxis(range: Range, full: Range, scale: FrequencyScale, change: (part: Range) => Range) {
  const part = change([
    frequencyPosition(range[0], full, scale),
    frequencyPosition(range[1], full, scale),
  ]);
  return part.map((position) => frequencyAt(position, full, scale)) as Range;
}

/** Like `zoomBy` for frequencies. `position` counts from the lower end. */
export function zoomFrequency(
  range: Range,
  full: Range,
  scale: FrequencyScale,
  factor: number,
  position: number,
): Range {
  return onAxis(range, full, scale, (part) => zoomBy(part, factor, position, 1, SMALLEST_PART));
}

/** Like `panBy` for frequencies. */
export function panFrequency(range: Range, full: Range, scale: FrequencyScale, part: number) {
  return onAxis(range, full, scale, (visible) => panBy(visible, part, 1));
}
