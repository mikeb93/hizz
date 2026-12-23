<script lang="ts">
  import { onMount, type Component } from 'svelte';
  import {
    chooseFile,
    connect,
    copyImage,
    DEFAULT_SETTINGS,
    quit,
    saveImage,
    saveSettings,
    start,
    type BackendEvent,
    type Failure,
    type OpenedFile,
    type Settings,
    updateMenu,
  } from './lib/backend';
  import DisplayPanel from './lib/DisplayPanel.svelte';
  import ExportPanel from './lib/ExportPanel.svelte';
  import { drawImage, FIXED_SIZES, toPixels, toPng, type ImageContent } from './lib/image';
  import LevelScale from './lib/LevelScale.svelte';
  import Licenses from './lib/Licenses.svelte';
  import Overview from './lib/Overview.svelte';
  import Plot from './lib/Plot.svelte';
  import Readings from './lib/Readings.svelte';
  import {
    channelText,
    detailsText,
    frequencyText,
    levelText,
    localise,
    pickLanguage,
    secondsText,
    signed,
    textsFor,
    timeText,
    WINDOW_NAMES,
    type Language,
  } from './lib/texts';
  import type { PlotView, Reading } from './lib/view';
  import { fullFrequency as completeAxis, type Range } from './lib/zoom';

  const appName = __APP_NAME__;
  const isMac = navigator.userAgent.includes('Mac');

  /** Nothing is shown until the settings are known, so the theme does not flicker. */
  let started = $state(false);
  let settings = $state.raw<Settings>(DEFAULT_SETTINGS);
  let systemLanguage = $state<string | null>(null);
  let systemIsDark = $state(false);
  let panel = $state<'display' | 'export' | null>(null);

  let file = $state.raw<OpenedFile | null>(null);
  let failure = $state.raw<Failure | null>(null);
  let analysed = $state(0);
  let finished = $state(false);
  let skippedPackets = $state(0);
  let bitsPerSecond = $state(0);
  let revision = $state(0);
  let dragging = $state(false);

  /** A single channel, or `null` for what the settings say. */
  let singleChannel = $state<number | null>(null);
  /** Visible part of the file, or `null` for all of it. */
  let timeZoom = $state.raw<Range | null>(null);
  let frequencyZoom = $state.raw<Range | null>(null);
  let cursor = $state.raw<Reading | null>(null);
  let points = $state.raw<Reading[]>([]);
  /** Read out by screen readers. */
  let announcement = $state('');

  let sizeChoice = $state(0);
  let exporting = $state(false);
  let exportMessage = $state.raw<{ text: string; failed: boolean } | null>(null);
  let showsLicenses = $state(false);
  let plot = $state<Plot>();
  /** Only in the version from the website. The store versions do not contain it at all. */
  let SupportNotice = $state.raw<Component<{ language: Language; file: number | null }> | null>(
    null,
  );
  if (__APP_VARIANT__ === 'direct') {
    void import('./lib/SupportNotice.svelte').then((module) => (SupportNotice = module.default));
  }
  /** Looks for new versions, with the same restriction. */
  let updateParts = $state.raw<typeof import('./lib/updates') | null>(null);
  let updates = $state.raw<InstanceType<(typeof import('./lib/updates'))['Updates']> | null>(null);

  /** Counts installations, with the same restriction. */
  let statisticsParts = $state.raw<typeof import('./lib/statistics') | null>(null);
  let statistics = $state.raw<InstanceType<
    (typeof import('./lib/statistics'))['Statistics']
  > | null>(null);

  async function startOnlineParts() {
    if (__APP_VARIANT__ !== 'direct') return;
    updateParts = await import('./lib/updates');
    updates = new updateParts.Updates();
    statisticsParts = await import('./lib/statistics');
    statistics = new statisticsParts.Statistics();
    await Promise.all([updates.start(), statistics.start()]);
    if (import.meta.env.MODE === 'update-test') {
      const { testUpdates } = await import('./lib/update-test');
      await testUpdates();
    }
  }
  let windowWidth = $state(0);
  let windowHeight = $state(0);
  let plotWidth = $state(0);

  const language = $derived(pickLanguage(settings.language, systemLanguage));
  const texts = $derived(textsFor(language));
  const theme = $derived(
    settings.theme === 'system' ? (systemIsDark ? 'dark' : 'light') : settings.theme,
  );
  const duration = $derived(finished ? analysed : Math.max(file?.expectedSeconds ?? 0, analysed));
  const axis = $derived(completeAxis(file?.sampleRate ?? 0, settings.scale));
  const frequency = $derived.by<Range>(() => {
    if (!frequencyZoom) return axis;
    // The logarithmic axis starts higher than the linear one.
    const low = Math.max(frequencyZoom[0], axis[0]);
    return low < frequencyZoom[1] ? [low, frequencyZoom[1]] : axis;
  });
  const view = $derived<PlotView>({
    time: timeZoom ?? [0, duration],
    frequency,
    scale: settings.scale,
    level: settings.level,
    colormap: settings.colormap,
  });
  const channelChoice = $derived(singleChannel ?? settings.channel);
  const channels = $derived.by<(number | null)[]>(() => {
    if (singleChannel !== null) return [singleChannel];
    const count = file?.channels ?? 0;
    if (settings.channel === 'average' && count > 1) return [null];
    return Array.from({ length: count }, (_, index) => index);
  });
  const details = $derived(file ? detailsText(file, bitsPerSecond, duration, texts) : '');
  const progress = $derived(duration > 0 ? Math.floor((analysed / duration) * 100) : null);
  const secondsPerPixel = $derived((view.time[1] - view.time[0]) / Math.max(1, plotWidth));
  const hertzPerPixel = $derived((frequency[1] - frequency[0]) / 500);
  const windowSize = $derived({
    width: Math.round(windowWidth * devicePixelRatio),
    height: Math.round(windowHeight * devicePixelRatio),
    scale: devicePixelRatio,
  });

  $effect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.lang = language;
  });

  function describe({ time, frequency, level }: Reading): string[] {
    return [
      timeText(time, secondsPerPixel, texts),
      frequencyText(frequency, hertzPerPixel, texts),
      levelText(level, texts),
    ];
  }

  const difference = $derived.by(() => {
    const [a, b] = points;
    if (!a || !b) return null;
    const time = b.time - a.time;
    const frequency = b.frequency - a.frequency;
    const level = a.level === null || b.level === null ? null : b.level - a.level;
    return [
      signed(secondsText(time, secondsPerPixel, texts), time),
      signed(frequencyText(frequency, hertzPerPixel, texts), frequency),
      level === null ? '–' : signed(`${localise(level.toFixed(1), texts)} dB`, level),
    ];
  });
  const pointName = (index: number) => texts.point(index === 0 ? 'A' : 'B');

  function handle(event: BackendEvent) {
    switch (event.type) {
      case 'dragging':
        dragging = event.active;
        break;
      case 'menu':
        chooseMenuItem(event.item);
        break;
      case 'opened':
        if (event.file !== file?.file) {
          showAll();
          singleChannel = null;
          cursor = null;
          points = [];
        }
        showsLicenses = false;
        // The empty window stays calm, the options appear with the first file.
        if (!file && panel === null && settings.sidebar) panel = 'display';
        file = event;
        failure = null;
        analysed = 0;
        finished = false;
        skippedPackets = 0;
        bitsPerSecond = 0;
        exportMessage = null;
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
        if (import.meta.env.MODE === 'e2e') void runEndToEnd();
        break;
      case 'failed':
        file = null;
        failure = event;
        showsLicenses = false;
        break;
    }
  }

  async function runBenchmark({ id, sampleRate }: OpenedFile) {
    const { benchmark } = await import('./lib/benchmark');
    await benchmark({ id, channel: 0, time: [0, duration], frequency: [0, sampleRate / 2] });
  }

  async function runEndToEnd() {
    const { endToEnd } = await import('./lib/end-to-end');
    await endToEnd();
  }

  function change(part: Partial<Settings>, store = true) {
    settings = { ...settings, ...part };
    if (store) persist();
  }

  function persist() {
    saveSettings(settings).catch((error: unknown) => console.error(error));
  }

  function chooseChannel(choice: 'all' | 'average' | number) {
    singleChannel = typeof choice === 'number' ? choice : null;
    if (typeof choice !== 'number') change({ channel: choice });
  }

  function togglePanel(name: 'display' | 'export') {
    // The licences cover the panels, so the first click only brings them back.
    if (!showsLicenses || panel !== name) panel = panel === name ? null : name;
    showsLicenses = false;
    exportMessage = null;
    // Export is only needed for a moment, so it does not count as the user's preference.
    if (name === 'display') change({ sidebar: panel === 'display' });
  }

  function showTime(range: Range) {
    timeZoom = range[1] - range[0] >= duration ? null : range;
  }

  function showFrequency(range: Range) {
    const isComplete = range[1] - range[0] >= (axis[1] - axis[0]) * 0.9999;
    frequencyZoom = isComplete ? null : range;
  }

  function showAll() {
    timeZoom = null;
    frequencyZoom = null;
  }

  function moveCursor(reading: Reading | null, byKey: boolean) {
    cursor = reading;
    if (reading && byKey) announcement = describe(reading).join(', ');
  }

  /** A third point starts a new measurement. */
  function pin(reading: Reading) {
    points = points.length >= 2 ? [reading] : [...points, reading];
    announcement = `${pointName(points.length - 1)}: ${describe(reading).join(', ')}`;
  }

  async function createImage(): Promise<HTMLCanvasElement> {
    if (!file) throw new Error('no file');
    const { id, name, channels: count } = file;
    const style = getComputedStyle(document.documentElement);
    const colour = (variable: string) => style.getPropertyValue(variable).trim();
    const readings = points.map((point, index) => `${pointName(index)}: ${describe(point).join('  ')}`);
    if (difference) readings.push(`${texts.difference}: ${difference.join('  ')}`);
    const analysis = `FFT ${settings.fftSize} · ${WINDOW_NAMES[settings.window]}`;
    const content: ImageContent = {
      id,
      title: name,
      details: `${details} · ${analysis}`,
      channels: channels.map((channel) => ({
        channel,
        name: count > 1 ? channelText(channel, count, texts) : '',
      })),
      view,
      points,
      readings,
      colours: {
        background: colour('--background'),
        text: colour('--text'),
        muted: colour('--text-muted'),
        marker: colour('--marker'),
      },
      texts,
    };
    return drawImage(content, [windowSize, ...FIXED_SIZES][sizeChoice] ?? windowSize);
  }

  async function exportWith(
    work: (canvas: HTMLCanvasElement) => Promise<string | null>,
    failed: () => string,
  ) {
    if (!file || !finished || exporting) return;
    exporting = true;
    exportMessage = null;
    try {
      const text = await work(await createImage());
      if (text) exportMessage = { text, failed: false };
    } catch (error) {
      console.error('export failed', error);
      exportMessage = { text: failed(), failed: true };
    }
    exporting = false;
  }

  const save = () =>
    exportWith(
      async (canvas) => ((await saveImage(await toPng(canvas))) ? texts.saved : null),
      () => texts.saveFailed,
    );

  const copy = () =>
    exportWith(
      async (canvas) => {
        await copyImage(toPixels(canvas), canvas.width);
        return texts.copied;
      },
      () => texts.copyFailed,
    );

  /** Entries of the menu bar, see src-tauri/src/menu.rs. */
  function chooseMenuItem(item: string) {
    if (item === 'open') void chooseFile();
    else if (item === 'settings') togglePanel('display');
    else if (item === 'licenses') showsLicenses = true;
    else if (item === 'updates') void updates?.check();
    else if (!file) return;
    else if (item === 'export') togglePanel('export');
    else if (item === 'zoomIn') plot?.zoom(0.8);
    else if (item === 'zoomOut') plot?.zoom(1.25);
    else if (item === 'showAll') showAll();
  }

  $effect(() => {
    if (isMac && started) updateMenu(file !== null).catch((error: unknown) => console.error(error));
  });

  function onkeydown(event: KeyboardEvent) {
    if (!(isMac ? event.metaKey : event.ctrlKey) || event.altKey || event.shiftKey) return;
    const key = event.key.toLowerCase();
    if (key === '+') chooseMenuItem('zoomIn');
    // On macOS the menu bar takes care of all others.
    else if (isMac) return;
    else if (key === 'o') chooseMenuItem('open');
    else if (key === 'e') chooseMenuItem('export');
    else if (key === ',') chooseMenuItem('settings');
    else if (key === '=') chooseMenuItem('zoomIn');
    else if (key === '-') chooseMenuItem('zoomOut');
    else if (key === '0') chooseMenuItem('showAll');
    else if (key === 'q') void quit();
    else return;
    event.preventDefault();
  }

  /** The usual shortcut and the menu item both lead here. */
  function oncopy(event: ClipboardEvent) {
    if (!file || !finished || getSelection()?.toString()) return;
    event.preventDefault();
    // The panel tells how it went.
    panel = 'export';
    void copy();
  }

  onMount(() => {
    const dark = matchMedia('(prefers-color-scheme: dark)');
    const update = () => (systemIsDark = dark.matches);
    update();
    dark.addEventListener('change', update);
    void (async () => {
      try {
        ({ settings, systemLanguage } = await start());
      } catch (error) {
        console.error('settings not available', error);
      }
      started = true;
      await connect(handle);
      await startOnlineParts();
    })();
    return () => dark.removeEventListener('change', update);
  });
</script>

<svelte:window
  bind:innerWidth={windowWidth}
  bind:innerHeight={windowHeight}
  {onkeydown}
/>
<svelte:document {oncopy} />

{#if started}
  <div class={['app', { dragging }]}>
    <header class={{ mac: isMac }} data-tauri-drag-region>
      <div class="title" data-tauri-drag-region>
        <h1 data-tauri-drag-region title={file?.name}>{file?.name ?? appName}</h1>
        {#if details}<p data-tauri-drag-region>{details}</p>{/if}
      </div>
      <button
        type="button"
        aria-expanded={panel === 'display'}
        aria-controls="panel"
        onclick={() => togglePanel('display')}
      >
        <svg width="18" height="15" viewBox="0 0 18 15" aria-hidden="true">
          <path d="M1 4h7M13 4h4M1 11h3M9 11h8" />
          <circle cx="10.5" cy="4" r="2.2" />
          <circle cx="6.5" cy="11" r="2.2" />
        </svg>
        {texts.display}
      </button>
      {#if file}
        <button
          type="button"
          aria-expanded={panel === 'export'}
          aria-controls="panel"
          onclick={() => togglePanel('export')}
        >
          {texts.export}
        </button>
      {/if}
      <button type="button" class="primary" onclick={() => chooseFile()}>{texts.open}</button>
    </header>

    <div class="middle">
      {#if showsLicenses}
        <Licenses {texts} onclose={() => (showsLicenses = false)} />
      {:else if file}
        <main class={{ zoomed: timeZoom || frequencyZoom }}>
          {#if timeZoom || frequencyZoom}
            <div class="overview">
              <Overview
                id={file.id}
                {view}
                {duration}
                maxFrequency={file.sampleRate / 2}
                {revision}
                label={texts.overview}
                onmove={showTime}
              />
            </div>
            <button type="button" class="show-all" onclick={showAll}>{texts.showAll}</button>
          {/if}
          <Plot
            bind:this={plot}
            {file}
            {channels}
            {view}
            {duration}
            fullFrequency={axis}
            {revision}
            {points}
            {cursor}
            {texts}
            ontime={showTime}
            onfrequency={showFrequency}
            onshowall={showAll}
            oncursor={moveCursor}
            onpin={pin}
            onclear={() => (points = [])}
          />
          <div class="measure" bind:clientWidth={plotWidth}></div>
          <div class="level">
            <LevelScale
              level={settings.level}
              colormap={settings.colormap}
              {texts}
              onchange={(level) => change({ level }, false)}
              onfinish={persist}
            />
          </div>
        </main>
      {:else}
        <main class="empty">
          <div class="drop">
            {#if failure}
              <div class="failure" role="alert">
                <strong>{failure.name}</strong>
                <p>
                  {failure.reason === 'unsupported' && failure.format
                    ? texts.unsupportedFormat(failure.format)
                    : texts.failures[failure.reason]}
                </p>
                {#if failure.reason === 'unsupported'}
                  <p>{texts.supported} {texts.formats}</p>
                {/if}
                {#if failure.format === 'AAC'}<p>{texts.aacHelp}</p>{/if}
                <details>
                  <summary>{texts.technicalDetails}</summary>
                  <code>{failure.reason}: {failure.detail}</code>
                </details>
              </div>
            {/if}
            <p class="invitation">{texts.emptyTitle}</p>
            <button type="button" class="primary" onclick={() => chooseFile()}>{texts.open}</button>
            {#if !failure}<p class="formats">{texts.formats}</p>{/if}
          </div>
        </main>
      {/if}

      {#if panel && !showsLicenses}
        <aside id="panel" aria-label={panel === 'display' ? texts.display : texts.exportTitle}>
          {#if panel === 'export' && file}
            <ExportPanel
              {texts}
              ready={finished}
              working={exporting}
              message={exportMessage}
              {windowSize}
              choice={sizeChoice}
              onchoice={(choice) => (sizeChoice = choice)}
              onsave={save}
              oncopy={copy}
            />
          {:else}
            <DisplayPanel
              {settings}
              channel={channelChoice}
              channelCount={file?.channels ?? 0}
              sampleRate={file?.sampleRate ?? null}
              modifier={isMac ? '⌘' : 'Ctrl'}
              {texts}
              onchange={change}
              onchannel={chooseChannel}
              onlicenses={() => (showsLicenses = true)}
            >
              {#if updateParts && updates}
                <updateParts.UpdateOptions {language} {updates} />
              {/if}
              {#if statisticsParts && statistics}
                <statisticsParts.StatisticsOptions {language} {statistics} />
              {/if}
            </DisplayPanel>
          {/if}
        </aside>
      {/if}
    </div>

    {#if updateParts && updates}
      <updateParts.UpdateNotice {language} {updates} />
      <!-- One question at a time. -->
      {#if statisticsParts && statistics && updates.automatic !== null && updates.step === null}
        <statisticsParts.StatisticsNotice {language} {statistics} />
      {/if}
    {/if}
    {#if SupportNotice}
      <SupportNotice {language} file={finished && file ? file.file : null} />
    {/if}
    {#if file && !showsLicenses}
      <footer>
        <div class="readings">
          {#if cursor || points.length > 0}
            <Readings
              pointer={cursor && describe(cursor)}
              points={points.map(describe)}
              {difference}
              {texts}
              onclear={() => (points = [])}
            />
          {:else}
            <p>{texts.hint}</p>
          {/if}
          <p>{texts.nextClick[points.length]}</p>
        </div>
        <div class="state">
          <div role="status">
            {#if file.ignoredFiles > 0}<p>{texts.onlyFirst(file.ignoredFiles + 1)}</p>{/if}
            {#if finished && skippedPackets > 0}<p>{texts.damagedParts}</p>{/if}
          </div>
          {#if !finished}
            <label>
              {texts.analysing}{progress === null ? '' : `, ${progress} %`}
              <progress max="100" value={progress}></progress>
            </label>
          {/if}
        </div>
      </footer>
    {/if}
    <p class="announcement" aria-live="polite">{announcement}</p>
  </div>
{/if}

<style>
  .app {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
    cursor: default;
    -webkit-user-select: none;
    user-select: none;
  }

  .app.dragging::after {
    position: absolute;
    z-index: 1;
    border: 3px solid var(--accent);
    content: '';
    inset: 0;
    pointer-events: none;
  }

  header {
    display: flex;
    flex: none;
    align-items: center;
    gap: 9px;
    height: 58px;
    box-sizing: border-box;
    padding: 0 14px 0 16px;
    border-bottom: 1px solid var(--line);
  }

  /* Space for the window buttons, which lie on top of the header. */
  header.mac {
    padding-left: 90px;
  }

  .title {
    flex: 1;
    min-width: 0;
  }

  h1,
  header p {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  h1 {
    font-size: 15px;
    font-weight: 650;
  }

  header p,
  footer {
    color: var(--text-muted);
  }

  svg {
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-width: 1.5;
  }

  .middle {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  main {
    display: grid;
    flex: 1;
    grid-template: 4px minmax(0, 1fr) 30px / 66px minmax(0, 1fr) 100px;
    min-width: 0;
    padding: 10px 0 0 4px;
    color: var(--text-muted);
    font-size: 12px;
  }

  main.zoomed {
    grid-template-rows: 38px minmax(0, 1fr) 30px;
  }

  .overview {
    grid-row: 1;
    grid-column: 2;
    padding-top: 2px;
  }

  .show-all {
    grid-row: 1;
    grid-column: 3;
    height: 26px;
    margin: 2px 8px 0 10px;
    padding: 0 4px;
    font-size: 12px;
  }

  /* Empty, only tells how wide the plot is. */
  .measure {
    grid-row: 1;
    grid-column: 2;
    height: 0;
  }

  .level {
    grid-row: 2;
    grid-column: 3;
    padding-left: 12px;
  }

  main.empty {
    display: flex;
    padding: 20px;
    font-size: 13px;
  }

  .drop {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    border: 2px dashed var(--border);
    border-radius: 14px;
    text-align: center;
  }

  .dragging .drop {
    border-color: var(--accent);
  }

  .invitation {
    color: var(--text);
    font-size: 17px;
  }

  .failure {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: 520px;
    margin-bottom: 14px;
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .failure strong {
    color: var(--error);
    font-size: 15px;
  }

  code {
    -webkit-user-select: text;
    user-select: text;
  }

  aside {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 18px;
    width: 256px;
    box-sizing: border-box;
    padding: 14px 16px;
    border-left: 1px solid var(--line);
    overflow-y: auto;
  }

  /* The rows in the panels look the same. */
  aside :global(section) {
    display: flex;
    flex-direction: column;
  }

  aside :global(label),
  aside :global(.row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 36px;
  }

  aside :global(fieldset) {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  aside :global(legend) {
    padding: 0;
    line-height: 30px;
  }

  aside :global(dl) {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 6px 10px;
    margin-top: 8px;
  }

  aside :global(dd) {
    font-weight: 600;
    text-align: right;
  }

  footer {
    display: flex;
    flex: none;
    align-items: center;
    gap: 16px;
    min-height: 56px;
    box-sizing: border-box;
    padding: 8px 16px;
    border-top: 1px solid var(--line);
  }

  .readings {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 16px;
  }

  .state {
    margin-left: auto;
    text-align: right;
  }

  .state label {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  progress {
    width: 120px;
    accent-color: var(--accent);
  }

  .announcement {
    position: absolute;
    overflow: hidden;
    width: 1px;
    height: 1px;
    clip-path: inset(50%);
  }
</style>
