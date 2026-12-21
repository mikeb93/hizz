import { expect, test } from 'vitest';
import {
  decimalStep,
  formatTime,
  frequencyAt,
  frequencyPosition,
  frequencyTicks,
  timeTicks,
} from './axes';

test('chooses round steps', () => {
  expect(decimalStep(22050, 10)).toBe(5000);
  expect(decimalStep(24000, 12)).toBe(2000);
  expect(decimalStep(1, 10)).toBeCloseTo(0.1);
});

test('formats times', () => {
  expect(formatTime(0)).toBe('0:00');
  expect(formatTime(75)).toBe('1:15');
  expect(formatTime(3725)).toBe('1:02:05');
  expect(formatTime(1.5, 0.5)).toBe('0:01.5');
  expect(formatTime(59.96, 0.1)).toBe('1:00.0');
});

test('places ticks along the axis', () => {
  expect(timeTicks([0, 300], 10).map((tick) => tick.label)).toEqual(
    ['0:00', '0:30', '1:00', '1:30', '2:00', '2:30', '3:00', '3:30', '4:00', '4:30', '5:00'],
  );
  expect(timeTicks([59.9, 60.1], 4).map((tick) => tick.label)).toEqual(
    ['0:59.90', '0:59.95', '1:00.00', '1:00.05', '1:00.10'],
  );
  const ticks = frequencyTicks([0, 24000], 'linear', 6);
  expect(ticks.map((tick) => tick.label)).toEqual(['0 Hz', '5 kHz', '10 kHz', '15 kHz', '20 kHz']);
  expect(ticks[1]?.position).toBeCloseTo(5 / 24);
});

test('spreads octaves evenly on a logarithmic axis', () => {
  const range: [number, number] = [20, 20480];
  expect(frequencyPosition(640, range, 'logarithmic')).toBeCloseTo(0.5);
  expect(frequencyAt(0.5, range, 'logarithmic')).toBeCloseTo(640);
  expect(frequencyAt(frequencyPosition(700, range, 'linear'), range, 'linear')).toBeCloseTo(700);

  const labels = (maxTicks: number) =>
    frequencyTicks(range, 'logarithmic', maxTicks).map((tick) => tick.label);
  expect(labels(12)).toEqual(
    ['20 Hz', '50 Hz', '100 Hz', '200 Hz', '500 Hz', '1 kHz', '2 kHz', '5 kHz', '10 kHz', '20 kHz'],
  );
  expect(labels(4)).toEqual(['100 Hz', '1 kHz', '10 kHz']);
  // A small part of the axis still gets labels.
  const zoomed = frequencyTicks([1000, 1500], 'logarithmic', 5);
  expect(zoomed.map((tick) => tick.label)).toEqual(
    ['1 kHz', '1.1 kHz', '1.2 kHz', '1.3 kHz', '1.4 kHz', '1.5 kHz'],
  );
  expect(zoomed[1]?.position).toBeCloseTo(Math.log(1.1) / Math.log(1.5));
});

test('returns no ticks for an empty or endless axis', () => {
  expect(timeTicks([0, 0], 10)).toEqual([]);
  expect(timeTicks([0, Infinity], 10)).toEqual([]);
  expect(frequencyTicks([0, NaN], 'linear', 5)).toEqual([]);
});
