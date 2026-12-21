import type { FrequencyScale } from './backend';

export interface Tick {
  value: number;
  label: string;
  /** Position between 0 (start of the axis) and 1 (end). */
  position: number;
}

const DECIMAL_STEPS = [1, 2, 5, 10];
const TIME_STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];

/** Smallest round step that gives at most `maxTicks` intervals. */
export function decimalStep(range: number, maxTicks: number): number {
  const raw = range / Math.max(1, maxTicks);
  const magnitude = 10 ** Math.floor(Math.log10(raw));
  const factor = DECIMAL_STEPS.find((step) => step * magnitude >= raw * (1 - 1e-9)) ?? 10;
  return factor * magnitude;
}

function timeStep(range: number, maxTicks: number): number {
  const raw = range / Math.max(1, maxTicks);
  if (raw <= 1) return decimalStep(range, maxTicks);
  return TIME_STEPS.find((step) => step >= raw) ?? Math.ceil(raw / 3600) * 3600;
}

function ticks(from: number, to: number, step: number, format: (value: number) => string): Tick[] {
  if (!(to > from) || !(step > 0) || !Number.isFinite(to - from)) return [];
  const result: Tick[] = [];
  for (let index = Math.ceil(from / step - 1e-9); index * step <= to + step * 1e-9; index += 1) {
    const value = index * step;
    result.push({ value, label: format(value), position: (value - from) / (to - from) });
  }
  return result;
}

export function formatTime(seconds: number, step = 1): string {
  const decimals = step >= 1 ? 0 : Math.min(6, Math.ceil(-Math.log10(step) - 1e-9));
  // Round first, so that 59.96 becomes 1:00.0 and not 0:60.0.
  const rounded = Number(seconds.toFixed(decimals));
  const hours = Math.floor(rounded / 3600);
  const minutes = Math.floor((rounded % 3600) / 60);
  const rest = (rounded % 60).toFixed(decimals).padStart(decimals ? decimals + 3 : 2, '0');
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}`
    : `${minutes}:${rest}`;
}

export function timeTicks([from, to]: [number, number], maxTicks: number): Tick[] {
  const step = timeStep(to - from, maxTicks);
  return ticks(from, to, step, (value) => formatTime(value, step));
}

/** Where a frequency lies between the lower (0) and the upper (1) end of the axis. */
export function frequencyPosition(
  value: number,
  [low, high]: [number, number],
  scale: FrequencyScale,
): number {
  return scale === 'linear'
    ? (value - low) / (high - low)
    : Math.log(value / low) / Math.log(high / low);
}

/** Opposite of `frequencyPosition`. */
export function frequencyAt(
  position: number,
  [low, high]: [number, number],
  scale: FrequencyScale,
): number {
  return scale === 'linear' ? low + position * (high - low) : low * (high / low) ** position;
}

function formatFrequency(value: number): string {
  return value >= 1000 ? `${Number((value / 1000).toFixed(3))} kHz` : `${Number(value.toFixed(1))} Hz`;
}

export function frequencyTicks(
  range: [number, number],
  scale: FrequencyScale,
  maxTicks: number,
): Tick[] {
  const [low, high] = range;
  // Less than an octave looks almost linear, and round steps fit better.
  if (scale === 'linear' || !(high / low > 2)) {
    const step = decimalStep(high - low, maxTicks);
    return ticks(low, high, step, formatFrequency).map((tick) => ({
      ...tick,
      position: frequencyPosition(tick.value, range, scale),
    }));
  }
  if (!(low > 0) || !Number.isFinite(high)) return [];
  const decades = Math.log10(high / low);
  const digits = [[1, 2, 5], [1, 3], [1]].find((set) => set.length * decades <= maxTicks) ?? [1];
  const result: Tick[] = [];
  for (let power = Math.floor(Math.log10(low)); 10 ** power <= high; power += 1) {
    for (const digit of digits) {
      const value = digit * 10 ** power;
      if (value < low * (1 - 1e-9) || value > high * (1 + 1e-9)) continue;
      const position = frequencyPosition(value, range, scale);
      result.push({ value, label: formatFrequency(value), position });
    }
  }
  return result;
}
