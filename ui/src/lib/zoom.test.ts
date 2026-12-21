import { expect, test } from 'vitest';
import { fullFrequency, panBy, panFrequency, zoomBy, zoomFrequency } from './zoom';

test('keeps the moment under the pointer in place', () => {
  expect(zoomBy([0, 100], 0.5, 0.2, 100)).toEqual([10, 60]);
  expect(zoomBy([10, 60], 0.5, 1, 100)).toEqual([35, 60]);
});

test('stays within the file', () => {
  expect(zoomBy([0, 50], 4, 0.5, 100)).toEqual([0, 100]);
  expect(zoomBy([80, 100], 2, 0, 100)).toEqual([60, 100]);
  expect(panBy([10, 20], -5, 100)).toEqual([0, 10]);
  expect(panBy([80, 90], 5, 100)).toEqual([90, 100]);
});

test('has a shortest range', () => {
  const [from, to] = zoomBy([10, 10.001], 0.0001, 0.5, 100);
  expect(to - from).toBeCloseTo(0.0005);
});

test('zooms frequencies by equal parts of the axis', () => {
  const linear = fullFrequency(40000, 'linear');
  expect(linear).toEqual([0, 20000]);
  expect(zoomFrequency(linear, linear, 'linear', 0.5, 0)).toEqual([0, 10000]);
  expect(panFrequency([0, 10000], linear, 'linear', 0.5)).toEqual([5000, 15000]);

  const logarithmic = fullFrequency(40000, 'logarithmic');
  expect(logarithmic).toEqual([20, 20000]);
  // The upper half of three decades.
  const [low, high] = zoomFrequency(logarithmic, logarithmic, 'logarithmic', 0.5, 1);
  expect(low).toBeCloseTo(20 * 10 ** 1.5);
  expect(high).toBeCloseTo(20000);
});
