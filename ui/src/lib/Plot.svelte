<!-- The spectrogram of each visible channel, with axes, crosshair and pinned points. -->
<script lang="ts">
  import { frequencyAt, frequencyPosition, frequencyTicks, timeTicks } from './axes';
  import { probePoint, type OpenedFile } from './backend';
  import ChannelView from './ChannelView.svelte';
  import { channelText, localise, type Texts } from './texts';
  import {
    contains,
    latestOnly,
    requestFor,
    type PlotView,
    type Position,
    type Reading,
  } from './view';
  import { panBy, panFrequency, zoomBy, zoomFrequency, type Range } from './zoom';

  interface Props {
    file: OpenedFile;
    channels: (number | null)[];
    view: PlotView;
    duration: number;
    /** The complete frequency axis. */
    fullFrequency: Range;
    revision: number;
    points: Reading[];
    cursor: Reading | null;
    texts: Texts;
    ontime: (time: Range) => void;
    onfrequency: (frequency: Range) => void;
    onshowall: () => void;
    /** `byKey` tells whether a screen reader has to announce the reading. */
    oncursor: (cursor: Reading | null, byKey: boolean) => void;
    onpin: (reading: Reading) => void;
    onclear: () => void;
  }

  const {
    file,
    channels,
    view,
    duration,
    fullFrequency,
    revision,
    points,
    cursor,
    texts,
    ontime,
    onfrequency,
    onshowall,
    oncursor,
    onpin,
    onclear,
  }: Props = $props();

  /** Space between two channels in pixels, see the style below. */
  const GAP = 6;
  /** A pointer that moves less than this is a click. */
  const CLICK_DISTANCE = 4;

  let plot: HTMLElement;
  let width = $state(0);
  let height = $state(0);
  let byKey = false;
  /** Where the pointer went down and where it was last, while the button is pressed. */
  let press: { x: number; y: number; lastX: number; lastY: number; moved: boolean } | null = null;
  let grabbing = $state(false);
  let pinchScale = 1;

  const heightOfChannel = (total: number) =>
    (total - GAP * (channels.length - 1)) / channels.length;
  const channelHeight = $derived(heightOfChannel(height));
  const horizontal = $derived(timeTicks(view.time, width / 90));
  const vertical = $derived(frequencyTicks(view.frequency, view.scale, channelHeight / 40));
  const isZoomed = $derived(
    view.time[1] - view.time[0] < duration ||
      view.frequency[1] - view.frequency[0] < (fullFrequency[1] - fullFrequency[0]) * 0.9999,
  );

  const x = (time: number) => ((time - view.time[0]) / (view.time[1] - view.time[0])) * 100;
  const y = (frequency: number) =>
    (1 - frequencyPosition(frequency, view.frequency, view.scale)) * 100;
  const isVisible = (place: Position, channel: number | null) =>
    place.channel === channel &&
    contains(view.time, place.time) &&
    contains(view.frequency, place.frequency);

  /** Channel and position (0 to 1, from the lower left corner) at a point of the window. */
  function locate(event: MouseEvent) {
    // Measured now, because `height` is still the old one right after the layout has changed.
    const rect = plot.getBoundingClientRect();
    const size = heightOfChannel(rect.height);
    const top = event.clientY - rect.top;
    const index = Math.min(channels.length - 1, Math.max(0, Math.floor(top / (size + GAP))));
    const part = (top - index * (size + GAP)) / size;
    return {
      channel: channels[index] ?? null,
      across: Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width)),
      up: 1 - Math.min(1, Math.max(0, part)),
    };
  }

  function placeCursor(event: MouseEvent) {
    const { channel, across, up } = locate(event);
    byKey = false;
    setCursor({
      channel,
      time: view.time[0] + across * (view.time[1] - view.time[0]),
      frequency: frequencyAt(up, view.frequency, view.scale),
    });
  }

  function setCursor(place: Position) {
    // The old level stays until the new one is known, so the footer does not flicker.
    oncursor({ ...place, level: cursor?.level ?? null }, byKey);
  }

  async function measure(place: Position): Promise<number | null> {
    const columns = Math.round(width * devicePixelRatio);
    const rows = Math.round(channelHeight * devicePixelRatio);
    if (columns < 1 || rows < 1) return null;
    // Exactly the image on the screen, so the reading belongs to the visible colour.
    const request = requestFor(file.id, place.channel, view, columns, rows);
    const column = Math.floor((x(place.time) / 100) * columns);
    const row = Math.floor((y(place.frequency) / 100) * rows);
    // On a sharp screen the pointer covers several rows and cannot reach each of them. The
    // loudest one counts, otherwise thin lines could be seen but not measured.
    const covered = Array.from({ length: Math.max(1, Math.round(devicePixelRatio)) }, (_, index) =>
      probePoint(
        request,
        Math.min(columns - 1, Math.max(0, column)),
        Math.min(rows - 1, Math.max(0, row + index)),
      ),
    );
    const levels = (await Promise.all(covered)).filter((level) => level !== null);
    return levels.length > 0 ? Math.max(...levels) : null;
  }

  const updateReading = latestOnly(async () => {
    const place = cursor;
    if (!place) return;
    const level = await measure(place);
    // Only while the crosshair is still there.
    if (cursor?.time === place.time && cursor.frequency === place.frequency) {
      if (cursor.level !== level) oncursor({ ...place, level }, byKey);
    }
  });

  $effect(() => {
    void [cursor?.time, cursor?.frequency, cursor?.channel, view, revision, file.id];
    void updateReading();
  });

  async function pin(place: Position) {
    const id = file.id;
    const level = await measure(place);
    if (id === file.id) onpin({ ...place, level });
  }

  function zoomTime(factor: number, position: number) {
    ontime(zoomBy(view.time, factor, position, duration));
  }

  function zoomVertical(factor: number, position: number) {
    onfrequency(zoomFrequency(view.frequency, fullFrequency, view.scale, factor, position));
  }

  function pan(right: number, up: number) {
    if (right !== 0) ontime(panBy(view.time, right, duration));
    if (up !== 0) onfrequency(panFrequency(view.frequency, fullFrequency, view.scale, up));
  }

  function onwheel(event: WheelEvent) {
    event.preventDefault();
    const { across, up } = locate(event);
    // Some mice report lines instead of pixels.
    const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 20 : 1;
    if (event.shiftKey) {
      // Some systems turn the wheel sideways while Shift is held.
      zoomVertical(Math.exp((event.deltaY || event.deltaX) * unit * 0.004), up);
    } else if (Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
      pan((event.deltaX * unit) / width, 0);
    } else {
      // Chromium reports a pinch as a wheel with Ctrl and small steps.
      zoomTime(Math.exp(event.deltaY * unit * (event.ctrlKey ? 0.015 : 0.004)), across);
    }
    placeCursor(event);
  }

  /** WebKit has its own events for the pinch gesture on a trackpad. */
  function watchPinch(node: HTMLElement) {
    type GestureEvent = MouseEvent & { scale: number };
    const start = (event: Event) => {
      event.preventDefault();
      pinchScale = 1;
    };
    const change = (event: Event) => {
      event.preventDefault();
      const { scale, shiftKey } = event as GestureEvent;
      if (!(scale > 0)) return;
      const { across, up } = locate(event as GestureEvent);
      if (shiftKey) zoomVertical(pinchScale / scale, up);
      else zoomTime(pinchScale / scale, across);
      pinchScale = scale;
    };
    node.addEventListener('gesturestart', start);
    node.addEventListener('gesturechange', change);
    return () => {
      node.removeEventListener('gesturestart', start);
      node.removeEventListener('gesturechange', change);
    };
  }

  function onpointerdown(event: PointerEvent) {
    if (event.button !== 0) return;
    const { clientX, clientY } = event;
    press = { x: clientX, y: clientY, lastX: clientX, lastY: clientY, moved: false };
    // Keeps the movement coming when the pointer leaves the plot.
    plot.setPointerCapture(event.pointerId);
  }

  function onpointermove(event: PointerEvent) {
    if (press) {
      const distance = Math.hypot(event.clientX - press.x, event.clientY - press.y);
      press.moved ||= distance >= CLICK_DISTANCE;
      if (press.moved && isZoomed) {
        grabbing = true;
        pan((press.lastX - event.clientX) / width, (event.clientY - press.lastY) / channelHeight);
      }
      if (press.moved) {
        press.lastX = event.clientX;
        press.lastY = event.clientY;
      }
    }
    placeCursor(event);
  }

  function onpointerup(event: PointerEvent) {
    const isClick = press !== null && !press.moved;
    endDrag();
    if (!isClick) return;
    placeCursor(event);
    if (cursor) void pin(cursor);
  }

  function endDrag() {
    press = null;
    grabbing = false;
  }

  /** Zooms the time axis around the crosshair, for the menu bar. */
  export function zoom(factor: number) {
    zoomTime(factor, anchor().across);
  }

  /** Position of the crosshair in the view, or its centre. */
  function anchor() {
    if (!cursor || !contains([0, 100], x(cursor.time))) return { across: 0.5, up: 0.5 };
    return { across: x(cursor.time) / 100, up: 1 - y(cursor.frequency) / 100 };
  }

  function moveCursor(right: number, up: number) {
    byKey = true;
    const start = anchor();
    const visible = cursor !== null && isVisible(cursor, cursor.channel);
    const clamp = (value: number) => Math.min(1, Math.max(0, value));
    let channel = cursor && channels.includes(cursor.channel) ? cursor.channel : channels[0];
    let height = visible ? start.up + up : 0.5;
    // Beyond the edge the crosshair goes on in the next channel.
    const next = channels.indexOf(channel ?? null) + (height > 1 ? -1 : height < 0 ? 1 : 0);
    if (channels[next] !== undefined && channels[next] !== channel) {
      channel = channels[next];
      height = height > 1 ? 0 : 1;
    }
    const across = visible ? clamp(start.across + right) : 0.5;
    setCursor({
      channel: channel ?? null,
      time: view.time[0] + across * (view.time[1] - view.time[0]),
      frequency: frequencyAt(clamp(height), view.frequency, view.scale),
    });
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.ctrlKey || event.metaKey) return;
    const direction = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, 1],
      ArrowDown: [0, -1],
    }[event.key] as [number, number] | undefined;
    const { across, up } = anchor();
    if (direction) {
      if (event.altKey) pan(direction[0] * 0.1, direction[1] * 0.1);
      else if (event.shiftKey && direction[1]) zoomVertical(direction[1] > 0 ? 0.8 : 1.25, up);
      else if (event.shiftKey) moveCursor(direction[0] * 0.1, 0);
      else moveCursor(direction[0] * 0.01, direction[1] * 0.01);
    } else if (event.key === '+' || event.key === '=') zoomTime(0.8, across);
    else if (event.key === '-' || event.key === '−') zoomTime(1.25, across);
    else if (event.key === '0') onshowall();
    else if (event.key === 'Escape') onclear();
    else if (event.key === 'Enter' && cursor) void pin(cursor);
    else return;
    event.preventDefault();
  }
</script>

<div class="frequencies" aria-hidden="true">
  {#each channels as channel (channel)}
    <div class="axis">
      {#each vertical as tick (tick.value)}
        <span style:bottom="{tick.position * 100}%">{localise(tick.label, texts)}</span>
      {/each}
    </div>
  {/each}
</div>
<!-- An application passes the arrow keys on, even while a screen reader is running. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={['plot', { zoomed: isZoomed, grabbing }]}
  role="application"
  aria-label={texts.plot}
  tabindex="0"
  bind:this={plot}
  bind:clientWidth={width}
  bind:clientHeight={height}
  {@attach watchPinch}
  {onwheel}
  {onpointerdown}
  {onpointermove}
  {onpointerup}
  onpointercancel={endDrag}
  onpointerleave={() => oncursor(null, false)}
  {onkeydown}
>
  {#each channels as channel (channel)}
    <div class="channel">
      <ChannelView
        id={file.id}
        {channel}
        {view}
        {revision}
        label={texts.plotOf(file.name, channelText(channel, file.channels, texts))}
      />
      {#if file.channels > 1}
        <span class="name" aria-hidden="true">{channelText(channel, file.channels, texts)}</span>
      {/if}
      {#if cursor && contains(view.time, cursor.time)}
        <div class="line vertical" style:left="{x(cursor.time)}%"></div>
        {#if isVisible(cursor, channel)}
          <div class="line horizontal" style:top="{y(cursor.frequency)}%"></div>
        {/if}
      {/if}
      {#if points[0]?.channel === channel && points[1]?.channel === channel}
        <svg aria-hidden="true">
          {#each ['back', 'front'] as layer (layer)}
            <line
              class={layer}
              x1="{x(points[0].time)}%"
              y1="{y(points[0].frequency)}%"
              x2="{x(points[1].time)}%"
              y2="{y(points[1].frequency)}%"
            />
          {/each}
        </svg>
      {/if}
      {#each points as point, index (index)}
        {#if isVisible(point, channel)}
          <div class="point" style:left="{x(point.time)}%" style:top="{y(point.frequency)}%">
            <b class={{ left: x(point.time) > 95, below: y(point.frequency) < 10 }}>
              {index === 0 ? 'A' : 'B'}
            </b>
          </div>
        {/if}
      {/each}
    </div>
  {/each}
</div>
<div class="times" aria-hidden="true">
  {#each horizontal as tick (tick.value)}
    <span style:left="{tick.position * 100}%">{localise(tick.label, texts)}</span>
  {/each}
</div>

<style>
  .frequencies,
  .plot {
    display: flex;
    grid-row: 2;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }

  .frequencies {
    grid-column: 1;
  }

  .plot {
    grid-column: 2;
    cursor: crosshair;
    touch-action: none;
    -webkit-user-select: none;
    user-select: none;
  }

  .plot.grabbing {
    cursor: grabbing;
  }

  .plot:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }

  .axis,
  .channel {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .channel {
    overflow: hidden;
  }

  .axis span {
    position: absolute;
    right: 9px;
    transform: translateY(50%);
    white-space: nowrap;
  }

  .name {
    position: absolute;
    top: 6px;
    left: 6px;
    padding: 0 5px;
    border-radius: 4px;
    background: rgb(0 0 0 / 0.6);
    color: #fff;
    pointer-events: none;
  }

  .line {
    position: absolute;
    background: var(--marker);
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.45);
    pointer-events: none;
  }

  .line.vertical {
    top: 0;
    bottom: 0;
    width: 1px;
  }

  .line.horizontal {
    right: 0;
    left: 0;
    height: 1px;
  }

  /* Shows that both points belong together. */
  svg {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  line {
    stroke: var(--marker);
    stroke-dasharray: 5 4;
    stroke-width: 1.5;
  }

  line.back {
    stroke: rgb(0 0 0 / 0.6);
    stroke-dasharray: none;
    stroke-width: 3;
  }

  .point {
    position: absolute;
    width: 12px;
    height: 12px;
    margin: -8px;
    border: 2px solid var(--marker);
    border-radius: 50%;
    box-shadow:
      0 0 0 1px #000,
      inset 0 0 0 1px #000;
    pointer-events: none;
  }

  .point b {
    position: absolute;
    bottom: 12px;
    left: 12px;
    padding: 0 5px;
    border-radius: 4px;
    background: var(--marker);
    color: #06201d;
  }

  .point b.left {
    right: 12px;
    left: auto;
  }

  .point b.below {
    top: 12px;
    bottom: auto;
  }

  .times {
    position: relative;
    grid-row: 3;
    grid-column: 2;
  }

  .times span {
    position: absolute;
    top: 7px;
    transform: translateX(-50%);
    white-space: nowrap;
  }
</style>
