<script lang="ts">
  import { onMount } from 'svelte';
  import { formatTime, frequencyTicks, timeTicks } from './lib/axes';
  import {
    chooseFile,
    connect,
    type BackendEvent,
    type FailureReason,
    type OpenedFile,
  } from './lib/backend';
  import ChannelView from './lib/ChannelView.svelte';

  const appName = __APP_NAME__;
  const level: [number, number] = [-110, 0];
  const messages: Record<FailureReason, string> = {
    notFound: 'The file no longer exists.',
    permissionDenied: 'The file cannot be read because permission is missing.',
    unsupported: 'This format is not supported. WAV and FLAC files work.',
    noAudioTrack: 'The file does not contain an audio track.',
    damaged: 'The file is damaged and contains no readable audio.',
    io: 'The file could not be read.',
    internal: 'The analysis stopped unexpectedly.',
  };

  let file = $state<OpenedFile | null>(null);
  let failure = $state<{ name: string; reason: FailureReason } | null>(null);
  let analysed = $state(0);
  let finished = $state(false);
  let skippedPackets = $state(0);
  let dragging = $state(false);
  let plotWidth = $state(0);
  let plotHeight = $state(0);

  const duration = $derived(finished ? analysed : Math.max(file?.expectedSeconds ?? 0, analysed));
  const maxFrequency = $derived((file?.sampleRate ?? 0) / 2);
  const details = $derived(
    file
      ? [
          file.codec.toUpperCase(),
          `${file.sampleRate / 1000} kHz`,
          file.bitsPerSample ? `${file.bitsPerSample} bit` : '',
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
    return skippedPackets > 0
      ? 'Done. Some damaged parts were skipped.'
      : 'Done';
  });
  const horizontal = $derived(timeTicks(duration, plotWidth / 90));
  const vertical = $derived(
    frequencyTicks(maxFrequency, plotHeight / Math.max(1, file?.channels ?? 1) / 40),
  );
  const channels = $derived(Array.from({ length: file?.channels ?? 0 }, (_, index) => index));
  const levels = [0, -20, -40, -60, -80, -100];

  function handle(event: BackendEvent) {
    switch (event.type) {
      case 'dragging':
        dragging = event.active;
        break;
      case 'opened':
        file = event;
        failure = null;
        analysed = 0;
        finished = false;
        skippedPackets = 0;
        break;
      case 'progress':
        if (event.id === file?.id) analysed = event.seconds;
        break;
      case 'finished':
        if (event.id !== file?.id) break;
        analysed = event.seconds;
        skippedPackets = event.skippedPackets;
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
      <div class="plot" bind:clientWidth={plotWidth} bind:clientHeight={plotHeight}>
        {#each channels as channel (channel)}
          <div class="channel">
            <ChannelView
              id={file.id}
              {channel}
              {duration}
              {maxFrequency}
              {level}
              {analysed}
              label="Spectrogram of {file.name}, channel {channel + 1}"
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
    <footer role="status">{status}</footer>
  {:else}
    <main class="empty">
      {#if failure}
        <p role="alert"><strong>{failure.name}</strong><br />{messages[failure.reason]}</p>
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
