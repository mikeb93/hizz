<script lang="ts">
  import { renderView } from './backend';
  import { decodeImage } from './pixels';
  import { latestOnly, requestFor, type PlotView } from './view';

  interface Props {
    id: number;
    /** `null` is the average of all channels. */
    channel: number | null;
    view: PlotView;
    /** Changes whenever there is something new to draw. */
    revision: number;
    label: string;
  }

  const { id, channel, view, revision, label }: Props = $props();

  let canvas: HTMLCanvasElement;
  let width = $state(0);
  let height = $state(0);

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
    void [id, channel, view, revision, width, height];
    void draw();
  });

  const draw = latestOnly(async () => {
    if (width < 1 || height < 1 || !(view.time[1] > view.time[0])) return;
    const request = requestFor(id, channel, view, width, height);
    try {
      const buffer = await renderView(request);
      if (request.id !== id) return;
      const image = decodeImage(buffer, request.width, request.height);
      // Resizing clears the canvas, so it happens together with drawing.
      if (canvas.width !== image.width) canvas.width = image.width;
      if (canvas.height !== image.height) canvas.height = image.height;
      canvas.getContext('2d')?.putImageData(image, 0, 0);
    } catch (error) {
      // Expected when another file was opened in the meantime.
      if (request.id === id) console.error('rendering failed', error);
    }
  });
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
