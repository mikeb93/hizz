// Measures rendering, transfer and drawing. Only used in benchmark builds.

import { finishBenchmark, renderView, type ViewRequest } from './backend';
import { decodeImage } from './pixels';

const ROUNDS = 60;

function describe(name: string, values: number[]): string {
  const sorted = [...values].sort((a, b) => a - b);
  const at = (part: number) => (sorted[Math.floor((sorted.length - 1) * part)] ?? 0).toFixed(1);
  return `${name}: median ${at(0.5)} ms, 95 % ${at(0.95)} ms, max ${at(1)} ms`;
}

function nextFrame(): Promise<number> {
  return new Promise((resolve) => requestAnimationFrame(resolve));
}

export async function benchmark(view: Omit<ViewRequest, 'width' | 'height' | 'level' | 'scale' | 'colormap'>) {
  const canvas = document.querySelector('canvas');
  const context = canvas?.getContext('2d');
  if (!canvas || !context) return finishBenchmark('no canvas');

  const lines = [navigator.userAgent];
  for (const [width, height] of [
    [1200, 600],
    [2400, 1200],
  ] as const) {
    canvas.width = width;
    canvas.height = height;
    const transfer: number[] = [];
    const draw: number[] = [];
    const total: number[] = [];
    for (let round = 0; round < ROUNDS; round += 1) {
      const start = await nextFrame();
      const begin = performance.now();
      const buffer = await renderView({
        ...view,
        width,
        height,
        scale: 'linear',
        colormap: 'inferno',
        level: [-110 + round, 0],
      });
      const received = performance.now();
      context.putImageData(decodeImage(buffer, width, height), 0, 0);
      // Reading a pixel back forces the drawing to finish.
      context.getImageData(0, 0, 1, 1);
      const drawn = performance.now();
      transfer.push(received - begin);
      draw.push(drawn - received);
      total.push((await nextFrame()) - start);
    }
    lines.push(
      `${width}x${height}`,
      describe('  render and transfer', transfer),
      describe('  draw', draw),
      describe('  frame to frame', total),
    );
  }
  return finishBenchmark(lines.join('\n'));
}
