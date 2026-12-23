<!-- Asks whether the installation may be counted. Only part of the version from the website. -->
<script lang="ts">
  import { STATISTICS_TEXTS, type Statistics } from './statistics.svelte';
  import type { Language } from './texts';

  interface Props {
    language: Language;
    statistics: Statistics;
  }

  const { language, statistics }: Props = $props();
  const texts = $derived(STATISTICS_TEXTS[language]);
</script>

{#if statistics.ready && statistics.allowed === null}
  <section class="notice" aria-label={texts.title}>
    <p role="status">{texts.question}</p>
    <button type="button" onclick={() => statistics.allow(true)}>{texts.yes}</button>
    <button type="button" onclick={() => statistics.allow(false)}>{texts.no}</button>
  </section>
{/if}
