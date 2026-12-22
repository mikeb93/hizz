<!-- Asks whether to look for updates and announces them. Only part of the version from the website. -->
<script lang="ts">
  import type { Language } from './texts';
  import { UPDATE_TEXTS, type Updates } from './updates.svelte';

  interface Props {
    language: Language;
    updates: Updates;
  }

  const { language, updates }: Props = $props();
  const texts = $derived(UPDATE_TEXTS[language]);
  const step = $derived(updates.step);
  const message = $derived.by(() => {
    if (step === null) return texts.question;
    if (step === 'current') return texts.current(__APP_VERSION__);
    if (step === 'available') return texts.available(updates.version);
    return texts[step];
  });
  const isWaiting = $derived(step === 'checking' || step === 'installing');
</script>

{#if step !== null || (updates.ready && updates.automatic === null)}
  <section class="notice" aria-label={texts.title}>
    <p role="status">{message}</p>
    {#if step === null}
      <button type="button" onclick={() => updates.allow(true)}>{texts.yes}</button>
      <button type="button" onclick={() => updates.allow(false)}>{texts.no}</button>
    {:else if step === 'installing' && updates.progress > 0 && updates.progress < 1}
      <progress max="1" value={updates.progress} aria-label={texts.installing}></progress>
    {:else if isWaiting}
      <progress aria-label={message}></progress>
    {:else}
      {#if step === 'available' && updates.canInstall}
        <button type="button" class="primary" onclick={() => updates.install()}>
          {texts.install}
        </button>
      {:else if step === 'available' || step === 'failed' || step === 'refused'}
        <button type="button" onclick={() => updates.openPage(language)}>{texts.page}</button>
      {/if}
      <button type="button" onclick={() => (updates.step = null)}>
        {step === 'available' ? texts.later : texts.close}
      </button>
    {/if}
  </section>
{/if}
