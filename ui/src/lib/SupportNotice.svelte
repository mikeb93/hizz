<!-- Asks for support now and then. Only part of the version from the website. -->
<script lang="ts">
  import { countFile, silenceSupport, SUPPORT_TEXTS } from './support';
  import type { Language } from './texts';
  import { openDownloadPage } from './website';

  interface Props {
    language: Language;
    /** Number of the file whose analysis is finished. */
    file: number | null;
  }

  const { language, file }: Props = $props();
  const texts = $derived(SUPPORT_TEXTS[language]);
  let visible = $state(false);
  let failed = $state(false);
  /** Another analysis of the same file does not count. */
  let counted: number | null = null;

  $effect(() => {
    if (file === null || file === counted) return;
    counted = file;
    countFile()
      .then((isDue) => (visible ||= isDue))
      .catch((error: unknown) => console.error(error));
  });

  async function support() {
    try {
      await openDownloadPage(language);
      visible = false;
    } catch {
      failed = true;
    }
  }

  function never() {
    visible = false;
    silenceSupport().catch((error: unknown) => console.error(error));
  }
</script>

{#if visible}
  <section class="notice" aria-label={texts.title}>
    <p role="status">{failed ? texts.failed : texts.request}</p>
    <button type="button" onclick={support}>{texts.support}</button>
    <button type="button" onclick={() => (visible = false)}>{texts.later}</button>
    <button type="button" onclick={never}>{texts.never}</button>
  </section>
{/if}
