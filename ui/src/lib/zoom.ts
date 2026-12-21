/** Start and end in seconds. */
export type TimeRange = [number, number];

/** Shortest visible time, a few samples of a usual file. */
const SHORTEST = 0.0005;

/** Moves a range so that it lies between 0 and `duration`. */
function fit(from: number, length: number, duration: number): TimeRange {
  const start = Math.min(Math.max(0, from), Math.max(0, duration - length));
  return [start, start + length];
}

/**
 * Scales the visible time. The moment at `position` (0 to 1 from left to right)
 * stays where it is. Factors below 1 zoom in.
 */
export function zoomBy(
  [from, to]: TimeRange,
  factor: number,
  position: number,
  duration: number,
): TimeRange {
  const length = Math.min(Math.max((to - from) * factor, SHORTEST), duration);
  const anchor = from + (to - from) * position;
  return fit(anchor - length * position, length, duration);
}

/** Moves the visible time by a part of its length. */
export function panBy([from, to]: TimeRange, part: number, duration: number): TimeRange {
  const length = to - from;
  return fit(from + length * part, length, duration);
}
