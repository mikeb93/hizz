import { expect, test } from 'vitest';
import { decimalStep, formatTime, frequencyTicks, timeTicks } from './axes';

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
  const ticks = frequencyTicks(24000, 6);
  expect(ticks.map((tick) => tick.label)).toEqual(['0 Hz', '5 kHz', '10 kHz', '15 kHz', '20 kHz']);
  expect(ticks[1]?.position).toBeCloseTo(5 / 24);
});

test('returns no ticks for an empty or endless axis', () => {
  expect(timeTicks([0, 0], 10)).toEqual([]);
  expect(timeTicks([0, Infinity], 10)).toEqual([]);
  expect(frequencyTicks(NaN, 5)).toEqual([]);
});
