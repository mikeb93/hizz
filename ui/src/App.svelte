<script lang="ts">
  import { onMount } from 'svelte';
  import { formatTime, frequencyTicks, timeTicks } from './lib/axes';
  import {
    chooseFile,
    connect,
    DEFAULT_SETTINGS,
    FFT_SIZES,
    saveSettings,
    type BackendEvent,
    type Failure,
    type FailureReason,
    type OpenedFile,
    type WindowName,
  } from './lib/backend';
  import ChannelView from './lib/ChannelView.svelte';
  import { panBy, zoomBy, type TimeRange } from './lib/zoom';

  const appName = __APP_NAME__;
  const level: [number, number] = [-110, 0];
  const messages: Record<FailureReason, string> = {
    notFound: 'The file no longer exists.',
    permissionDenied: 'The file cannot be read because permission is missing.',
    unsupported: 'This format is not supported.',
    protected: 'The file is copy-protected and cannot be shown.',
    noAudioTrack: 'The file does not contain an audio track.',
    damaged: 'The file is damaged and contains no readable audio.',
    io: 'The file could not be read.',
    internal: 'The analysis stopped unexpectedly.',
  };
  const formats = 'Supported: WAV, AIFF, FLAC, ALAC, MP3, AAC-LC, Vorbis and Opus.';
  const windows: Record<WindowName, string> = {
    hann: 'Hann',
    hamming: 'Hamming',
    blackmanHarris: 'Blackman-Harris',
  };

  let file = $state<OpenedFile | null>(null);
  let failure = $state<Failure | null>(null);
  let analysed = $state(0);
  let finished = $state(false);
  let skippedPackets = $state(0);
  let bitsPerSecond = $state(0);
  let revision = $state(0);
  let fftSize = $state(4096);
  let windowName = $state<WindowName>('hann');
  let channelChoice = $state<'all' | 'average' | number>('all');
  /** Visible part of the file, or `null` for all of it. */
  let zoom = $state.raw<TimeRange | null>(null);
  /** Last pointer position while the view is being moved. */
  let dragX: number | null = null;
  let dragging = $state(false);
  let plotWidth = $state(0);
  let plotHeight = $state(0);

  const duration = $derived(finished ? analysed : Math.max(file?.expectedSeconds ?? 0, analysed));
  const maxFrequency = $derived((file?.sampleRate ?? 0) / 2);
  const frequency = $derived<[number, number]>([0, maxFrequency]);
  const time = $derived<TimeRange>(zoom ?? [0, duration]);
  const details = $derived(
    file
      ? [
          [...new Set([file.container, file.codec])].join(' '),
          `${file.sampleRate / 1000} kHz`,
          file.bitsPerSample ? `${file.bitsPerSample} bit` : '',
          bitsPerSecond > 0 ? `${Math.round(bitsPerSecond / 1000)} kbit/s` : '',
          file.channels === 1 ? 'mono' : file.channels === 2 ? 'stereo' : `${file.channels} channels`,
          duration > 0 ? formatTime(duration) : '',
        ]
          .filter(Boolean)
          .join(' · ')
      : '',
  );
  const status = $derived.by(() => {
    if (!file) return '';
    if (!finished) {
      return duration > 0 ? `Analysing, ${Math.floor((analysed / duration) * 100)} %` : 'Analysing';
    }
    return skippedPackets > 0 ? 'Done. Damaged parts are missing or shown as silence.' : 'Done';
  });
  const horizontal = $derived(timeTicks(time, plotWidth / 90));
  const allChannels = $derived(Array.from({ length: file?.channels ?? 0 }, (_, index) => index));
  const channels = $derived.by<(number | null)[]>(() => {
    if (channelChoice === 'all') return allChannels;
    return [channelChoice === 'average' ? null : channelChoice];
  });
  const vertical = $derived(
    frequencyTicks(frequency, 'linear', plotHeight / Math.max(1, channels.length) / 40),
  );
  const levels = [0, -20, -40, -60, -80, -100];

  function handle(event: BackendEvent) {
    switch (event.type) {
      case 'dragging':
        dragging = event.active;
        break;
      case 'opened':
        if (event.file !== file?.file) {
          zoom = null;
          channelChoice = 'all';
        }
        file = event;
        failure = null;
        analysed = 0;
        finished = false;
        skippedPackets = 0;
        bitsPerSecond = 0;
        break;
      case 'progress':
        if (event.id !== file?.id) break;
        analysed = event.seconds;
        revision += 1;
        break;
      case 'refined':
        if (event.id === file?.id) revision += 1;
        break;
      case 'finished':
        if (event.id !== file?.id) break;
        analysed = event.seconds;
        skippedPackets = event.skippedPackets;
        bitsPerSecond = event.bitsPerSecond;
        revision += 1;
        finished = true;
        if (import.meta.env.MODE === 'benchmark') void runBenchmark(file);
        break;
      case 'failed':
        file = null;
        failure = event;
        break;
    }
  }

  async function runBenchmark({ id, sampleRate }: OpenedFile) {
    const { benchmark } = await import('./lib/benchmark');
    await benchmark({ id, channel: 0, time: [0, duration], frequency: [0, sampleRate / 2] });
  }

  function show(range: TimeRange) {
    zoom = range[1] - range[0] >= duration ? null : range;
  }

  function onwheel(event: WheelEvent) {
    event.preventDefault();
    // Some mice report lines instead of pixels.
    const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 20 : 1;
    if (Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
      show(panBy(time, (event.deltaX * unit) / plotWidth, duration));
    } else {
      const { left } = (event.currentTarget as HTMLElement).getBoundingClientRect();
      const factor = Math.exp(event.deltaY * unit * 0.004);
      show(zoomBy(time, factor, (event.clientX - left) / plotWidth, duration));
    }
  }

  function onpointerdown(event: PointerEvent) {
    if (event.button !== 0 || !zoom) return;
    dragX = event.clientX;
    // Keeps the movement coming when the pointer leaves the plot.
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onpointermove(event: PointerEvent) {
    if (dragX === null || !zoom) return;
    show(panBy(time, (dragX - event.clientX) / plotWidth, duration));
    dragX = event.clientX;
  }

  function endDrag() {
    dragX = null;
  }

  function applySettings() {
    void saveSettings({ ...DEFAULT_SETTINGS, fftSize, window: windowName });
  }

  onMount(() => {
    void connect(handle);
  });
</script>

<div class={["app", { dragging }]}>
  <header>
    <div class="title">
      <h1>{file?.name ?? appName}</h1>
      {#if details}<p>{details}</p>{/if}
    </div>
    {#if file}
      <label>
        FFT size
        <select bind:value={fftSize} onchange={applySettings}>
          {#each FFT_SIZES as size (size)}<option value={size}>{size}</option>{/each}
        </select>
      </label>
      <label>
        Window
        <select bind:value={windowName} onchange={applySettings}>
          {#each Object.entries(windows) as [value, label] (value)}
            <option {value}>{label}</option>
          {/each}
        </select>
      </label>
      {#if file.channels > 1}
        <label>
          Channel
          <select bind:value={channelChoice}>
            <option value="all">All</option>
            <option value="average">Average</option>
            {#each allChannels as channel (channel)}
              <option value={channel}>{channel + 1}</option>
            {/each}
          </select>
        </label>
      {/if}
    {/if}
    <button type="button" onclick={() => chooseFile()}>Open…</button>
  </header>

  {#if file}
    <main>
      <div class="frequencies" aria-hidden="true">
        {#each channels as channel (channel)}
          <div class="axis">
            {#each vertical as tick (tick.value)}
              <span style:bottom="{tick.position * 100}%">{tick.label}</span>
            {/each}
          </div>
        {/each}
      </div>
      <!-- Keys and buttons for zooming follow together with the final controls. -->
      <div
        class="plot"
        role="group"
        bind:clientWidth={plotWidth}
        bind:clientHeight={plotHeight}
        {onwheel}
        {onpointerdown}
        {onpointermove}
        onpointerup={endDrag}
        onpointercancel={endDrag}
        ondblclick={() => (zoom = null)}
      >
        {#each channels as channel (channel)}
          <div class="channel">
            <ChannelView
              id={file.id}
              {channel}
              {time}
              {frequency}
              scale="linear"
              colormap="inferno"
              {level}
              {revision}
              label="Spectrogram of {file.name}, {channel === null
                ? 'average of all channels'
                : `channel ${channel + 1}`}"
            />
          </div>
        {/each}
      </div>
      <div class="scale" aria-hidden="true">
        <div class="gradient"></div>
        <div class="axis">
          {#each levels as value (value)}
            <span style:bottom="{((value - level[0]) / (level[1] - level[0])) * 100}%">{value === 0 ? '0 dBFS' : value}</span>
          {/each}
        </div>
      </div>
      <div class="times" aria-hidden="true">
        {#each horizontal as tick (tick.value)}
          <span style:left="{tick.position * 100}%">{tick.label}</span>
        {/each}
      </div>
    </main>
    <footer>
      <span role="status">{status}</span>
      {#if file.ignoredFiles > 0}
        <span>Only the first of {file.ignoredFiles + 1} files was opened.</span>
      {/if}
      {#if zoom}<button type="button" onclick={() => (zoom = null)}>Show all</button>{/if}
    </footer>
  {:else}
    <main class="empty">
      {#if failure}
        <p role="alert">
          <strong>{failure.name}</strong><br />
          {#if failure.reason === 'unsupported'}
            {failure.format
              ? `This format is not supported: ${failure.format}.`
              : messages.unsupported}<br />{formats}
          {:else}
            {messages[failure.reason]}
          {/if}
        </p>
      {/if}
      <p>Drop an audio file here to see its spectrogram.</p>
    </main>
  {/if}
</div>

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
    box-sizing: border-box;
    border: 2px solid transparent;
  }

  .app.dragging {
    border-color: var(--accent);
  }

  header {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.6rem 1rem;
  }

  .title {
    flex: 1;
    min-width: 0;
  }

  h1,
  p {
    margin: 0;
  }

  h1 {
    overflow: hidden;
    font-size: 1rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  header p,
  label,
  footer {
    color: var(--text-muted);
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
  }

  button {
    padding: 0.4rem 0.9rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    color: inherit;
    font: inherit;
  }

  label {
    white-space: nowrap;
  }

  footer {
    display: flex;
    align-items: center;
    gap: 1rem;
    min-height: 1.4rem;
  }

  footer button {
    margin-left: auto;
    padding: 0 0.6rem;
  }

  select:focus-visible,
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  main {
    display: grid;
    flex: 1;
    grid-template: minmax(0, 1fr) 1.6rem / 4.2rem minmax(0, 1fr) 5rem;
    min-height: 0;
    padding: 0.4rem 0.6rem 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }

  main.empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1rem;
    font-size: 1rem;
    text-align: center;
  }

  main.empty strong {
    color: var(--text);
  }

  .frequencies,
  .plot {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }

  .axis,
  .channel {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .axis span {
    position: absolute;
    right: 0.5rem;
    transform: translateY(50%);
    white-space: nowrap;
  }

  .scale {
    display: flex;
    gap: 0.4rem;
    padding-left: 0.6rem;
  }

  .scale .axis span {
    right: auto;
    left: 0;
  }

  /* A few entries of the colour map in the engine, enough for a smooth scale. */
  .gradient {
    width: 0.7rem;
    background: linear-gradient(
      to top,
      rgb(0 0 4),
      rgb(40 11 84),
      rgb(101 21 110),
      rgb(159 42 99),
      rgb(212 72 66),
      rgb(245 125 21),
      rgb(250 193 39),
      rgb(252 255 164)
    );
  }

  .times {
    position: relative;
    grid-column: 2;
  }

  .times span {
    position: absolute;
    top: 0.3rem;
    transform: translateX(-50%);
  }

  footer {
    padding: 0.4rem 1rem 0.6rem;
  }
</style>
