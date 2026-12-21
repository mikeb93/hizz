<!-- The whole file in a narrow strip, with a frame around the visible section. -->
<script lang="ts">
  import { frequencyPosition } from './axes';
  import ChannelView from './ChannelView.svelte';
  import type { PlotView } from './view';
  import type { Range } from './zoom';

  interface Props {
    id: number;
    view: PlotView;
    duration: number;
    maxFrequency: number;
    revision: number;
    label: string;
    onmove: (time: Range) => void;
  }

  const { id, view, duration, maxFrequency, revision, label, onmove }: Props = $props();

  let strip: HTMLElement;
  /** Distance between the pointer and the start of the section in seconds. */
  let grip: number | null = null;

  const whole = $derived<PlotView>({
    ...view,
    time: [0, duration],
    frequency: [0, maxFrequency],
    scale: 'linear',
  });
  const left = $derived((view.time[0] / duration) * 100);
  const right = $derived((1 - view.time[1] / duration) * 100);
  const bottom = $derived(frequencyPosition(view.frequency[0], [0, maxFrequency], 'linear') * 100);
  const top = $derived(100 - (view.frequency[1] / maxFrequency) * 100);

  function timeAt(event: PointerEvent): number {
    const { left, width } = strip.getBoundingClientRect();
    return ((event.clientX - left) / width) * duration;
  }

  function moveTo(start: number) {
    const length = view.time[1] - view.time[0];
    const from = Math.min(Math.max(0, start), duration - length);
    onmove([from, from + length]);
  }

  function onpointerdown(event: PointerEvent) {
    if (event.button !== 0) return;
    const time = timeAt(event);
    const [from, to] = view.time;
    // A click outside of the section centres it there.
    grip = time >= from && time <= to ? time - from : (to - from) / 2;
    strip.setPointerCapture(event.pointerId);
    moveTo(time - grip);
  }

  function onpointermove(event: PointerEvent) {
    if (grip !== null) moveTo(timeAt(event) - grip);
  }

  function endDrag() {
    grip = null;
  }
</script>

<!-- By keyboard the section is moved in the plot itself. -->
<div
  class="overview"
  role="presentation"
  bind:this={strip}
  {onpointerdown}
  {onpointermove}
  onpointerup={endDrag}
  onpointercancel={endDrag}
>
  <ChannelView {id} channel={null} view={whole} {revision} {label} />
  <div class="veil" style:width="{left}%"></div>
  <div class="veil end" style:width="{right}%"></div>
  <div
    class="section"
    style:left="{left}%"
    style:right="{right}%"
    style:top="{top}%"
    style:bottom="{bottom}%"
  ></div>
</div>

<style>
  .overview {
    position: relative;
    height: 26px;
    touch-action: none;
  }

  .veil {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    background: var(--background);
    opacity: 0.72;
  }

  .veil.end {
    right: 0;
    left: auto;
  }

  .section {
    position: absolute;
    min-width: 6px;
    min-height: 4px;
    margin: -2px;
    border: 2px solid var(--marker);
    border-radius: 4px;
    box-shadow: 0 0 0 1px #000;
  }
</style>
