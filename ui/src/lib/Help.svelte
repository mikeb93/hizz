<!-- Name of an option with a button that explains it below the row. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    /** Id of the control in the same row. */
    control: string;
    /** Name of the button for screen readers. */
    question: string;
    row: Snippet;
    children: Snippet;
  }

  const { label, control, question, row, children }: Props = $props();
  let open = $state(false);
</script>

<div class="row">
  <span>
    <label for={control}>{label}</label>
    <button
      type="button"
      aria-label={question}
      aria-expanded={open}
      aria-controls="{control}-help"
      onclick={() => (open = !open)}
    >
      ?
    </button>
  </span>
  {@render row()}
</div>
<div id="{control}-help" class="text" hidden={!open}>{@render children()}</div>

<style>
  span {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  button {
    width: 18px;
    height: 18px;
    padding: 0;
    border-radius: 50%;
    font-size: 11px;
    font-weight: 650;
  }

  .text {
    margin: 2px 0 8px;
    padding: 9px 11px;
    border-left: 3px solid var(--accent);
    border-radius: 3px;
    background: var(--surface);
    line-height: 1.45;
  }

  .text :global(p + p),
  .text :global(dl) {
    margin-top: 7px;
  }

  .text :global(dl) {
    display: block;
  }

  .text :global(dt) {
    margin-top: 6px;
    font-weight: 600;
  }

  .text :global(dd) {
    font-weight: 400;
    text-align: left;
  }
</style>
