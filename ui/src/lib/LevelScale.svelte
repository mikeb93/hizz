<!-- Colour scale with two handles for the darkest and the brightest level. -->
<script lang="ts">
  import type { ColormapName } from './backend';
  import { gradient } from './colormaps';
  import { localise, type Texts } from './texts';

  interface Props {
    level: [number, number];
    colormap: ColormapName;
    texts: Texts;
    onchange: (level: [number, number]) => void;
    /** The user has let go of a handle. */
    onfinish: () => void;
  }

  const { level, colormap, texts, onchange, onfinish }: Props = $props();

  const LOWEST = -160;
  const HIGHEST = 0;
  /** Smallest distance between the handles in dB. */
  const GAP = 5;
  const LABELS = [0, -20, -40, -60, -80, -100, -120, -140, -160];
  const KEYS: Record<string, number> = {
    ArrowUp: 1,
    ArrowRight: 1,
    ArrowDown: -1,
    ArrowLeft: -1,
    PageUp: 10,
    PageDown: -10,
    Home: -200,
    End: 200,
  };

  let track: HTMLElement;
  let height = $state(0);
  let dragged = $state<0 | 1 | null>(null);

  const top = (value: number) => (value / LOWEST) * 100;
  // Labels give way to the values at the handles. A line of text is 16 pixels high.
  const spacing = $derived((16 / Math.max(1, height)) * -LOWEST);
  const labels = $derived(
    LABELS.filter((value) => level.every((own) => Math.abs(own - value) > spacing)),
  );

  function move(handle: 0 | 1, value: number) {
    const [low, high] = level;
    const rounded = Math.round(value);
    onchange(
      handle === 0
        ? [Math.max(LOWEST, Math.min(rounded, high - GAP)), high]
        : [low, Math.min(HIGHEST, Math.max(rounded, low + GAP))],
    );
  }

  function valueAt(event: PointerEvent): number {
    const { top, height } = track.getBoundingClientRect();
    return ((event.clientY - top) / height) * LOWEST;
  }

  function onpointerdown(event: PointerEvent) {
    if (event.button !== 0) return;
    const value = valueAt(event);
    dragged = Math.abs(value - level[0]) < Math.abs(value - level[1]) ? 0 : 1;
    track.setPointerCapture(event.pointerId);
    track.querySelectorAll<HTMLElement>('[role=slider]')[dragged]?.focus();
    // Otherwise the browser takes the focus away again.
    event.preventDefault();
    move(dragged, value);
  }

  function endDrag() {
    if (dragged === null) return;
    dragged = null;
    onfinish();
  }

  function onkeydown(event: KeyboardEvent, handle: 0 | 1) {
    const step = KEYS[event.key];
    if (step === undefined || event.altKey || event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    move(handle, level[handle] + step);
    onfinish();
  }
</script>

<div class="scale">
  <!-- The handles inside are the accessible controls. -->
  <div
    class="track"
    role="presentation"
    bind:this={track}
    {onpointerdown}
    onpointermove={(event) => dragged !== null && move(dragged, valueAt(event))}
    onpointerup={endDrag}
    onpointercancel={endDrag}
  >
    <div class="bar">
      <div
        class="colours"
        style:background-image={gradient(colormap, 'to top')}
        style:top="{top(level[1])}%"
        style:height="{top(level[0]) - top(level[1])}%"
      ></div>
      <div
        class="loudest"
        style:background-image={gradient(colormap, 'to top')}
        style:height="{top(level[1])}%"
      ></div>
    </div>
    {#each [0, 1] as const as handle (handle)}
      <div
        class="handle"
        role="slider"
        tabindex="0"
        aria-orientation="vertical"
        aria-label={handle === 0 ? texts.darkest : texts.brightest}
        aria-valuemin={handle === 0 ? LOWEST : level[0] + GAP}
        aria-valuemax={handle === 0 ? level[1] - GAP : HIGHEST}
        aria-valuenow={level[handle]}
        aria-valuetext="{level[handle]} dBFS"
        style:top="{top(level[handle])}%"
        onkeydown={(event) => onkeydown(event, handle)}
      ></div>
    {/each}
  </div>
  <div class="labels" aria-hidden="true" bind:clientHeight={height}>
    {#each labels as value (value)}
      <span style:top="{top(value)}%">{localise(String(value), texts)}</span>
    {/each}
    {#each level as value, handle (handle)}
      <span class="own" style:top="{top(value)}%">
        {localise(String(value), texts)}{handle === 1 ? ' dBFS' : ''}
      </span>
    {/each}
  </div>
</div>

<style>
  .scale {
    display: flex;
    height: 100%;
  }

  .track {
    position: relative;
    width: 24px;
    cursor: ns-resize;
    touch-action: none;
  }

  .bar {
    position: absolute;
    inset: 0 5px;
    overflow: hidden;
    border-radius: 3px;
    background: #000;
  }

  .colours,
  .loudest {
    position: absolute;
    right: 0;
    left: 0;
  }

  /* Everything above the upper handle has the last colour. */
  .loudest {
    top: 0;
    background-position: top;
    background-size: 100% 10000%;
  }

  .handle {
    position: absolute;
    left: 0;
    width: 24px;
    height: 11px;
    box-sizing: border-box;
    border-radius: 6px;
    background: var(--text);
    box-shadow: 0 0 0 2px var(--background);
    transform: translateY(-50%);
  }

  .handle:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }

  .labels {
    position: relative;
    flex: 1;
  }

  .labels span {
    position: absolute;
    left: 7px;
    color: var(--text-muted);
    transform: translateY(-50%);
    white-space: nowrap;
  }

  .labels .own {
    color: var(--text);
    font-weight: 600;
  }
</style>
