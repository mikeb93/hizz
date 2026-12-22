<!-- Part of the panel "Display". Only part of the version from the website. -->
<script lang="ts">
  import type { Language } from './texts';
  import { UPDATE_TEXTS, type Updates } from './updates.svelte';

  interface Props {
    language: Language;
    updates: Updates;
  }

  const { language, updates }: Props = $props();
  const texts = $derived(UPDATE_TEXTS[language]);
</script>

<label>
  {texts.daily}
  <input
    type="checkbox"
    checked={updates.automatic === true}
    onchange={(event) => updates.allow(event.currentTarget.checked)}
  />
</label>
<button
  type="button"
  disabled={updates.step === 'checking' || updates.step === 'installing'}
  onclick={() => updates.check()}
>
  {texts.now}
</button>

<style>
  input {
    accent-color: var(--accent);
  }

  button {
    align-self: flex-start;
  }
</style>
