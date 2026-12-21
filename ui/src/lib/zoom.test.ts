import { expect, test } from 'vitest';
import { panBy, zoomBy } from './zoom';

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
