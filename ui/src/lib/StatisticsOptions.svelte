<!-- Part of the panel "Display". Only part of the version from the website. -->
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

<label>
  {texts.option}
  <input
    type="checkbox"
    checked={statistics.allowed === true}
    onchange={(event) => statistics.allow(event.currentTarget.checked)}
  />
</label>

<style>
  input {
    accent-color: var(--accent);
  }
</style>
