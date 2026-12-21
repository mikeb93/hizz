<!-- License notices of all software that is part of the app. -->
<script lang="ts">
  import type { Texts } from './texts';

  interface Props {
    texts: Texts;
    onclose: () => void;
  }

  const { texts, onclose }: Props = $props();
  const notices = import('virtual:licenses').then((module) => module.default);
  let opened = $state<Record<string, boolean>>({});

  const keyOf = (entry: { name: string; version: string }) => `${entry.name} ${entry.version}`;

  /** Moves the keyboard focus here, so that Esc works and screen readers read the title. */
  function focus(node: HTMLElement) {
    node.focus();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') onclose();
  }
</script>

<svelte:window {onkeydown} />

<main>
  <div class="top">
    <h2 tabindex="-1" {@attach focus}>{texts.licenses}</h2>
    <button type="button" onclick={onclose}>{texts.back}</button>
  </div>
  <p>{__APP_NAME__} {__APP_VERSION__}. {texts.licensesIntro}</p>
  {#await notices then { packages, texts: licenseTexts }}
    <ul>
      {#each packages as entry (keyOf(entry))}
        <li>
          <details ontoggle={(event) => (opened[keyOf(entry)] = event.currentTarget.open)}>
            <summary>
              <strong>{entry.name}</strong> {entry.version} <span>{entry.license}</span>
            </summary>
            {#if opened[keyOf(entry)]}
              <p>{texts.sourceCode} {entry.source}</p>
              {#each entry.texts as text (text)}<pre>{licenseTexts[text]}</pre>{/each}
            {/if}
          </details>
        </li>
      {/each}
    </ul>
  {:catch}
    <p role="alert">{texts.licensesFailed}</p>
  {/await}
</main>

<style>
  main {
    flex: 1;
    min-width: 0;
    padding: 18px 24px;
    overflow-y: auto;
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 6px;
  }

  h2 {
    margin: 0;
    font-size: 17px;
    outline: none;
  }

  ul {
    margin: 14px 0 0;
    padding: 0;
    list-style: none;
  }

  li {
    border-top: 1px solid var(--line);
  }

  summary {
    padding: 7px 0;
  }

  span {
    color: var(--text-muted);
  }

  details p,
  pre {
    margin: 0 0 12px 16px;
    -webkit-user-select: text;
    user-select: text;
  }

  pre {
    padding: 12px;
    border-radius: 6px;
    background: var(--surface);
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
