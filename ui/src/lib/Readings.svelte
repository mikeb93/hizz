<!-- Reading of the pointer, the kept points and how far they are apart. -->
<script lang="ts">
  import type { Texts } from './texts';

  interface Props {
    /** Time, frequency and level as text, or `null` if the pointer is elsewhere. */
    pointer: string[] | null;
    points: string[][];
    difference: string[] | null;
    texts: Texts;
    onclear: () => void;
  }

  const { pointer, points, difference, texts, onclear }: Props = $props();
  const names = $derived([texts.time, texts.frequency, texts.level]);
</script>

<dl>
  <div class="pointer">
    <dt>{texts.pointer}</dt>
    <dd>
      {#each pointer ?? ['–', '–', '–'] as value, index (index)}
        <span data-name={names[index]}>{value}</span>
      {/each}
    </dd>
  </div>
  {#each points as point, index (index)}
    <div class={['kept', { second: index === 1 }]}>
      <dt aria-label={texts.point(index === 0 ? 'A' : 'B')}>{index === 0 ? 'A' : 'B'}</dt>
      <dd>
        {#each point as value, index (index)}<span>{value}</span>{/each}
      </dd>
    </div>
  {/each}
  {#if difference}
    <div class="difference">
      <dt>{texts.difference}</dt>
      <dd>
        {#each difference as value, index (index)}<span>{value}</span>{/each}
      </dd>
    </div>
  {/if}
</dl>
{#if points.length > 0}
  <button type="button" aria-label={texts.removePoints} onclick={onclear}>{texts.remove}</button>
{/if}

<style>
  /* Pointer | A above B | difference */
  dl {
    display: grid;
    grid-template-rows: 20px 20px;
    grid-template-columns: repeat(3, auto);
    column-gap: 16px;
  }

  dl > div + div {
    padding-left: 16px;
    border-left: 1px solid var(--line);
  }

  .pointer,
  .difference {
    grid-row: 1 / 3;
  }

  .kept {
    display: flex;
    align-items: center;
    grid-column: 2;
    gap: 10px;
  }

  .second {
    grid-row: 2;
  }

  .difference {
    grid-column: 3;
  }

  /* The columns are named instead. */
  .pointer dt {
    position: absolute;
    overflow: hidden;
    width: 1px;
    height: 1px;
    clip-path: inset(50%);
  }

  dt {
    font-size: 12px;
    line-height: 18px;
  }

  /* Looks like the mark in the image. */
  .kept dt {
    width: 18px;
    border-radius: 4px;
    background: var(--marker);
    color: #06201d;
    font-weight: 700;
    text-align: center;
  }

  dd {
    display: flex;
    gap: 12px;
    color: var(--text);
    font-weight: 600;
    white-space: nowrap;
  }

  .pointer span::before {
    display: block;
    color: var(--text-muted);
    content: attr(data-name);
    font-size: 12px;
    font-weight: 400;
    line-height: 18px;
  }

  /* Wide enough for most values, so the columns line up and nothing moves all the time. */
  span:nth-child(-n + 2) {
    min-width: 60px;
  }

  span:nth-child(3) {
    min-width: 80px;
  }
</style>
