<!-- Analysis and view options. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { DEFAULT_SETTINGS, FFT_SIZES, type Settings } from './backend';
  import { COLORMAPS, gradient } from './colormaps';
  import Help from './Help.svelte';
  import { channelText, localise, WINDOW_NAMES, type Texts } from './texts';

  interface Props {
    settings: Settings;
    /** The visible channels, `null` for the average. */
    channel: 'all' | 'average' | number;
    channelCount: number;
    /** Samples per second, or `null` without a file. */
    sampleRate: number | null;
    /** Name of the modifier key on this system. */
    modifier: string;
    texts: Texts;
    onchange: (change: Partial<Settings>) => void;
    onchannel: (channel: 'all' | 'average' | number) => void;
    onlicenses: () => void;
    /** Further options for the app. */
    children?: Snippet;
  }

  const {
    settings,
    channel,
    channelCount,
    sampleRate,
    modifier,
    texts,
    onchange,
    onchannel,
    onlicenses,
    children,
  }: Props = $props();

  const rounded = (value: number) =>
    localise(value < 100 ? value.toFixed(1) : value.toFixed(0), texts);

  function chooseChannel(value: string) {
    onchannel(value === 'all' || value === 'average' ? value : Number(value));
  }

  function reset() {
    const { fftSize, window, scale, colormap, level } = DEFAULT_SETTINGS;
    onchange({ fftSize, window, scale, colormap, level });
    onchannel('all');
  }
</script>

<section aria-labelledby="analysis-title">
  <h2 id="analysis-title">{texts.analysis}</h2>
  <Help label={texts.fftSize} control="fft-size" question={texts.fftHelp}>
    {#snippet row()}
      <select
        id="fft-size"
        value={settings.fftSize}
        onchange={(event) => onchange({ fftSize: Number(event.currentTarget.value) })}
      >
        {#each FFT_SIZES as size (size)}<option value={size}>{size}</option>{/each}
      </select>
    {/snippet}
    <p>{texts.fftMeaning}</p>
    <p>{texts.fftChoice}</p>
    {#if sampleRate}
      <p>
        {texts.fftNow(
          rounded((settings.fftSize / sampleRate) * 1000),
          rounded(sampleRate / settings.fftSize),
        )}
      </p>
    {/if}
  </Help>
  <Help label={texts.window} control="window" question={texts.windowHelp}>
    {#snippet row()}
      <select
        id="window"
        value={settings.window}
        onchange={(event) =>
          onchange({ window: event.currentTarget.value as Settings['window'] })}
      >
        {#each Object.entries(WINDOW_NAMES) as [value, name] (value)}
          <option {value}>{name}</option>
        {/each}
      </select>
    {/snippet}
    <p>{texts.windowMeaning}</p>
    <dl>
      {#each texts.windowChoices as [name, meaning] (name)}
        <dt>{name}</dt>
        <dd>{meaning}</dd>
      {/each}
    </dl>
  </Help>
  {#if channelCount !== 1}
    <label>
      {texts.channel}
      <select
        value={String(channel)}
        onchange={(event) => chooseChannel(event.currentTarget.value)}
      >
        <option value="all">{texts.allChannels}</option>
        <option value="average">{texts.average}</option>
        {#each { length: channelCount }, index (index)}
          <option value={String(index)}>{channelText(index, channelCount, texts)}</option>
        {/each}
      </select>
    </label>
  {/if}
</section>

<section aria-labelledby="view-title">
  <h2 id="view-title">{texts.view}</h2>
  <div class="row" role="radiogroup" aria-labelledby="scale-title">
    <span id="scale-title">{texts.frequency}</span>
    <div class="segments">
      {#each ['linear', 'logarithmic'] as const as scale (scale)}
        <label>
          <input
            type="radio"
            name="scale"
            value={scale}
            checked={settings.scale === scale}
            onchange={() => onchange({ scale })}
          />
          <span>{texts[scale]}</span>
        </label>
      {/each}
    </div>
  </div>
  <fieldset>
    <legend>{texts.colormap}</legend>
    <div class="maps">
      {#each COLORMAPS as colormap (colormap)}
        <label>
          <input
            type="radio"
            name="colormap"
            value={colormap}
            checked={settings.colormap === colormap}
            onchange={() => onchange({ colormap })}
          />
          <span>
            <i style:background-image={gradient(colormap, 'to right')}></i>
            {texts.colormaps[colormap]}
          </span>
        </label>
      {/each}
    </div>
  </fieldset>
  <dl>
    <dt>{texts.brightest}</dt>
    <dd>{localise(String(settings.level[1]), texts)} dBFS</dd>
    <dt>{texts.darkest}</dt>
    <dd>{localise(String(settings.level[0]), texts)} dBFS</dd>
  </dl>
  <button type="button" onclick={reset}>{texts.reset}</button>
</section>

<section aria-labelledby="app-title">
  <h2 id="app-title">{texts.app}</h2>
  <label>
    {texts.theme}
    <select
      value={settings.theme}
      onchange={(event) => onchange({ theme: event.currentTarget.value as Settings['theme'] })}
    >
      {#each Object.entries(texts.themes) as [value, name] (value)}
        <option {value}>{name}</option>
      {/each}
    </select>
  </label>
  <label>
    {texts.language}
    <select
      value={settings.language}
      onchange={(event) =>
        onchange({ language: event.currentTarget.value as Settings['language'] })}
    >
      <option value="system">{texts.systemLanguage}</option>
      <option value="de">Deutsch</option>
      <option value="en">English</option>
    </select>
  </label>
  {@render children?.()}
  <details>
    <summary>{texts.shortcuts}</summary>
    <dl class="keys">
      {#each texts.shortcutList(modifier) as [keys, action] (keys)}
        <dt>{action}</dt>
        <dd>{keys}</dd>
      {/each}
    </dl>
    <p>{texts.mouseHelp}</p>
  </details>
  <button type="button" onclick={onlicenses}>{texts.licenses}</button>
</section>

<style>
  .segments {
    display: flex;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: 7px;
    background: var(--surface);
  }

  .segments label,
  .maps label {
    position: relative;
    min-height: 0;
  }

  /* The text next to it shows the state. It stays there for keyboard and screen reader. */
  input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
  }

  .segments span {
    padding: 3px 9px;
    border-radius: 5px;
  }

  .segments input:checked + span {
    background: var(--accent);
    color: var(--on-accent);
  }

  input:focus-visible + span {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .maps {
    margin: 0 -8px;
  }

  .maps span {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    height: 28px;
    padding: 0 7px;
    border: 1px solid transparent;
    border-radius: 7px;
  }

  .maps input:checked + span {
    border-color: var(--accent);
  }

  .maps i {
    width: 92px;
    height: 12px;
    border-radius: 3px;
    box-shadow: 0 0 0 1px var(--border);
  }

  button {
    align-self: flex-start;
    margin-top: 8px;
  }

  details {
    margin-top: 4px;
  }

  .keys {
    margin: 6px 0;
  }
</style>
