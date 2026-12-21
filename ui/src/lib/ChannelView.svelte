<script lang="ts">
  import { renderView, type ColormapName, type FrequencyScale } from './backend';
  import { decodeImage } from './pixels';

  interface Props {
    id: number;
    /** `null` is the average of all channels. */
    channel: number | null;
    /** Visible part of the file in seconds. */
    time: [number, number];
    /** Visible frequencies in Hz. */
    frequency: [number, number];
    scale: FrequencyScale;
    colormap: ColormapName;
    level: [number, number];
    /** Changes whenever there is something new to draw. */
    revision: number;
    label: string;
  }

  const { id, channel, time, frequency, scale, colormap, level, revision, label }: Props =
    $props();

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
    void [id, channel, time, frequency, scale, colormap, level, revision, width, height];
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
      if (width < 1 || height < 1 || !(time[1] > time[0])) break;
      const request = {
        id,
        channel,
        width,
        height,
        time,
        frequency,
        scale,
        level,
        colormap,
      };
      try {
        const buffer = await renderView(request);
        if (request.id !== id) continue;
        const image = decodeImage(buffer, request.width, request.height);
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
