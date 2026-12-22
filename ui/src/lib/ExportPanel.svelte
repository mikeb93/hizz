<!-- Size of the exported image, saving and copying. -->
<script lang="ts">
  import { FIXED_SIZES, type ImageSize } from './image';
  import type { Texts } from './texts';

  interface Props {
    texts: Texts;
    /** Exporting makes sense only once the analysis is finished. */
    ready: boolean;
    working: boolean;
    message: { text: string; failed: boolean } | null;
    windowSize: ImageSize;
    /** Index into the list of sizes, 0 is the window. */
    choice: number;
    onchoice: (choice: number) => void;
    watermark: boolean;
    onwatermark: (watermark: boolean) => void;
    onsave: () => void;
    oncopy: () => void;
  }

  const {
    texts,
    ready,
    working,
    message,
    windowSize,
    choice,
    onchoice,
    watermark,
    onwatermark,
    onsave,
    oncopy,
  }: Props = $props();

  const sizes = $derived([windowSize, ...FIXED_SIZES]);
</script>

<section aria-labelledby="export-title">
  <h2 id="export-title">{texts.exportTitle}</h2>
  <fieldset>
    <legend>{texts.size}</legend>
    {#each sizes as size, index (index)}
      <label class="size">
        <input
          type="radio"
          name="size"
          value={index}
          checked={choice === index}
          onchange={() => onchoice(index)}
        />
        <span>
          {#if index === 0}{texts.sameAsWindow}<br />{/if}
          <span class={{ muted: index === 0 }}>{size.width} × {size.height}</span>
        </span>
      </label>
    {/each}
  </fieldset>
  <label class="watermark">
    <input
      type="checkbox"
      checked={watermark}
      onchange={(event) => onwatermark(event.currentTarget.checked)}
    />
    <span>{texts.watermark}</span>
  </label>
  <button type="button" class="primary" disabled={!ready || working} onclick={onsave}>
    {texts.save}
  </button>
  <button type="button" disabled={!ready || working} onclick={oncopy}>{texts.copy}</button>
  <p role="status" class={{ failed: message?.failed }}>
    {#if working}{texts.working}{:else if !ready}{texts.exportWaits}{:else}{message?.text ?? ''}{/if}
  </p>
</section>

<style>
  .size,
  .watermark {
    justify-content: flex-start;
    gap: 9px;
    padding: 5px 0;
  }

  input {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--accent);
  }

  .muted {
    color: var(--text-muted);
  }

  button {
    margin-top: 8px;
  }

  p {
    min-height: 3em;
    margin-top: 10px;
  }

  .failed {
    color: var(--error);
  }
</style>
