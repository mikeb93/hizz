import { expect, test, vi } from 'vitest';
import { decodeImage } from './pixels';

test('replaces colour numbers by colours', () => {
  vi.stubGlobal(
    'ImageData',
    class {
      constructor(
        readonly data: Uint8ClampedArray,
        readonly width: number,
        readonly height: number,
      ) {}
    },
  );
  const bytes = new Uint8Array(1024 + 2);
  bytes.set([10, 20, 30, 255], 7 * 4);
  bytes.set([7, 0], 1024);
  const image = decodeImage(bytes.buffer, 2, 1);
  expect([...image.data]).toEqual([10, 20, 30, 255, 0, 0, 0, 0]);
  vi.unstubAllGlobals();
});
