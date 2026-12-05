<script lang="ts">
  // The card every widget sits in: title bar (drag to move), Keep on top,
  // More options, Close, and the screen below. Colours come from the theme
  // variables in app.css.
  import type { Snippet } from 'svelte';
  import { text } from '../text';
  import type { Tool } from '../../widgets/tool';

  let {
    tool,
    pinned,
    flashing = false,
    colours,
    onpin,
    onclose,
    width,
    height,
    options,
    children,
  }: {
    tool: Tool;
    pinned: boolean;
    /** Brought to the front: the border flashes once. */
    flashing?: boolean;
    /** The theme's CSS variables (`--card: …;`), from lib/window/theme.ts. */
    colours: string;
    onpin: () => void;
    /** The × at the top right: close this widget. */
    onclose: () => void;
    /** The size's own shape: the card fills its window but never gets
     * smaller than this (the window can be dragged bigger). */
    width: number;
    height: number;
    /** The More options panel; given a function that closes it and the id it must use. */
    options: Snippet<[() => void, string]>;
    children: Snippet;
  } = $props();

  const optionsId = $props.id();
  let optionsOpen = $state(false);
  let moreButton: HTMLButtonElement;

  function closeOptions() {
    optionsOpen = false;
    moreButton.focus();
  }
</script>

<section
  class="card"
  aria-label={tool.label}
  data-flash={flashing ? '' : undefined}
  style={colours}
  style:width="100vw"
  style:height="100vh"
  style:min-width="{width}px"
  style:min-height="{height}px"
>
  <header class="title-bar" data-tauri-drag-region>
    <div class="app-icon" aria-hidden="true" data-tauri-drag-region>
      <tool.icon />
    </div>
    <h1 data-tauri-drag-region>{tool.title}</h1>
    <button
      class="icon-button"
      class:on={pinned}
      aria-label={text.widget.keepOnTop}
      aria-pressed={pinned}
      onclick={onpin}
    >
      <svg aria-hidden="true" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 3h6l-1 7 3 3H7l3-3-1-7z"></path><path d="M12 13v8"></path></svg>
    </button>
    <button
      class="icon-button"
      class:on={optionsOpen}
      aria-label={text.widget.moreOptions}
      aria-expanded={optionsOpen}
      aria-controls={optionsOpen ? `${optionsId}-options` : undefined}
      bind:this={moreButton}
      onclick={() => (optionsOpen = !optionsOpen)}
    >
      <svg aria-hidden="true" width="15" height="15" viewBox="0 0 24 24" fill="currentColor"><circle cx="5" cy="12" r="1.6"></circle><circle cx="12" cy="12" r="1.6"></circle><circle cx="19" cy="12" r="1.6"></circle></svg>
    </button>
    <button class="icon-button close" aria-label={text.widget.close} onclick={onclose}>
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"></path></svg>
    </button>
  </header>

  {#if optionsOpen}
    {@render options(closeOptions, `${optionsId}-options`)}
  {/if}

  <div class="body">
    {@render children()}
  </div>
</section>

<style>
  .card {
    position: relative;
    box-sizing: border-box;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    color: var(--text);
    overflow: hidden;
  }
  .card[data-flash] {
    animation: flash 900ms ease-out;
  }
  @keyframes flash {
    0%,
    60% {
      box-shadow: inset 0 0 0 2px var(--accent);
    }
    100% {
      box-shadow: inset 0 0 0 2px transparent;
    }
  }
  .title-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    flex: none;
    user-select: none;
  }
  .app-icon {
    width: 20px;
    height: 20px;
    border-radius: 4px;
    background: var(--accent);
    color: var(--on-accent);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  h1 {
    font-size: 13px;
    font-weight: 600;
    margin: 0;
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .icon-button {
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--sub);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .icon-button:hover {
    background: var(--hover);
  }
  .icon-button.on {
    background: var(--soft);
    color: var(--accent-text);
  }
  /* Like a Windows title bar's close button. */
  .icon-button.close:hover {
    background: #c42b1c;
    color: #ffffff;
  }
  .icon-button.close:active {
    background: #b22a1b;
    color: #ffffff;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    /* Notices (service stopped, an update, the tray tip) can stack up:
       scroll rather than cut the screen off. */
    overflow-y: auto;
    scrollbar-width: thin;
  }
</style>
