<script lang="ts">
  // The More options panel shown over a widget's screen: size, theme,
  // restore at sign-in, and close. Escape closes it.
  import { onMount } from 'svelte';
  import { text } from '../text';
  import type { Preferences, ThemeChoice, WidgetSize } from '../window/widget-window';

  let {
    id,
    sizes,
    size,
    preferences,
    onsize,
    ontheme,
    onrestore,
    onclosewidget,
    ondismiss,
  }: {
    id: string;
    /** The tool's sizes, smallest first. */
    sizes: WidgetSize[];
    size: WidgetSize;
    preferences: Preferences;
    onsize: (size: WidgetSize) => void;
    ontheme: (theme: ThemeChoice) => void;
    onrestore: (on: boolean) => void;
    onclosewidget: () => void;
    /** Escape pressed: close the panel. */
    ondismiss: () => void;
  } = $props();

  const themes: ThemeChoice[] = ['system', 'light', 'dark'];
  let panel: HTMLElement;

  onMount(() => {
    panel.querySelector<HTMLElement>('input:checked, input, button')?.focus();
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.stopPropagation();
      ondismiss();
    }
  }
</script>

<!-- The panel only exists while open, so Escape anywhere in the widget closes it. -->
<svelte:window {onkeydown} />

<div class="panel" {id} role="group" aria-label={text.widget.options} bind:this={panel}>
  {#if sizes.length > 1}
    <div class="choice" role="radiogroup" aria-labelledby="{id}-size">
      <span class="caption" id="{id}-size">{text.widget.size}</span>
      {#each sizes as option (option)}
        <label>
          <input
            type="radio"
            name="{id}-size"
            checked={option === size}
            onchange={() => onsize(option)}
          />
          {text.widget.sizes[option]}
        </label>
      {/each}
    </div>
  {/if}

  <div class="choice" role="radiogroup" aria-labelledby="{id}-theme">
    <span class="caption" id="{id}-theme">{text.widget.theme}</span>
    {#each themes as option (option)}
      <label>
        <input
          type="radio"
          name="{id}-theme"
          checked={option === preferences.theme}
          onchange={() => ontheme(option)}
        />
        {text.widget.themes[option]}
      </label>
    {/each}
  </div>

  <label class="check">
    <input
      type="checkbox"
      checked={preferences.restoreAtSignIn}
      onchange={(event) => onrestore(event.currentTarget.checked)}
    />
    {text.widget.restoreAtSignIn}
  </label>

  <button class="close" onclick={onclosewidget}>{text.widget.close}</button>
</div>

<style>
  .panel {
    position: absolute;
    top: 44px;
    right: 8px;
    left: 8px;
    max-height: calc(100% - 52px);
    overflow-y: auto;
    box-sizing: border-box;
    z-index: 10;
    padding: 10px 12px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--card);
    box-shadow: 0 8px 16px rgba(0, 0, 0, 0.14);
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 12px;
  }
  .choice {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .caption {
    width: 100%;
    font-size: 11px;
    color: var(--sub);
  }
  label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  input {
    accent-color: var(--accent);
    margin: 0;
  }
  .close {
    align-self: flex-start;
    height: 28px;
    padding: 0 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font-size: 12px;
    cursor: pointer;
  }
</style>
