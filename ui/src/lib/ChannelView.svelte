<script lang="ts">
  import { renderView } from './backend';

  interface Props {
    id: number;
    channel: number;
    duration: number;
    maxFrequency: number;
    level: [number, number];
    /** Changes whenever new columns are available. */
    analysed: number;
    label: string;
  }

  const { id, channel, duration, maxFrequency, level, analysed, label }: Props = $props();

  let canvas: HTMLCanvasElement;
  let width = $state(0);
  let height = $state(0);
  let busy = false;
  let outdated = false;

  $effect(() => {
    const observer = new ResizeObserver(([entry]) => {
      if (!entry) return;
      width = Math.round(entry.contentRect.width * devicePixelRatio);
      height = Math.round(entry.contentRect.height * devicePixelRatio);
    });
    observer.observe(canvas);
    return () => observer.disconnect();
  });

  $effect(() => {
    // Every value that is read here triggers a new image.
    void [id, channel, duration, maxFrequency, level, analysed, width, height];
    void draw();
  });

  /** Requests one image at a time and skips states that are already outdated. */
  async function draw() {
    if (busy) {
      outdated = true;
      return;
    }
    busy = true;
    do {
      outdated = false;
      if (width < 1 || height < 1 || !(duration > 0)) break;
      const request = {
        id,
        channel,
        width,
        height,
        time: [0, duration] as [number, number],
        frequency: [0, maxFrequency] as [number, number],
        level,
      };
      try {
        const pixels = new Uint8ClampedArray(await renderView(request));
        if (request.id !== id) continue;
        const image = new ImageData(pixels, request.width, request.height);
        // Resizing clears the canvas, so it happens together with drawing.
        if (canvas.width !== image.width) canvas.width = image.width;
        if (canvas.height !== image.height) canvas.height = image.height;
        canvas.getContext('2d')?.putImageData(image, 0, 0);
      } catch (error) {
        // Expected when another file was opened in the meantime.
        if (request.id === id) console.error('rendering failed', error);
      }
    } while (outdated);
    busy = false;
  }
</script>

<div role="img" aria-label={label}>
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  div {
    height: 100%;
  }

  canvas {
    display: block;
    width: 100%;
    height: 100%;
    background: #000;
  }
</style>
