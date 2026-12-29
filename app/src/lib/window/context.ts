import { getContext, setContext } from 'svelte';
import { KeptMap } from '../state/remember.svelte';
import type { WidgetSize, WidgetWindow } from './widget-window';

const KEY = Symbol('widget-window');

/** Called once by the root component (App.svelte) or a test. */
export function provideWidgetWindow(window: WidgetWindow): void {
  setContext(KEY, window);
}

/** The widget's own window: pin, size, close, open other widgets. */
export function useWidgetWindow(): WidgetWindow {
  const window = getContext<WidgetWindow | undefined>(KEY);
  if (!window) throw new Error('No WidgetWindow provided');
  return window;
}

/** The context entry tests pass to render() to supply a window. */
export function widgetWindowContext(window: WidgetWindow): [symbol, unknown] {
  return [KEY, window];
}

const RESIZE_KEY = Symbol('widget-resize');

/** Called by WidgetHost: how a screen switches its widget to another size. */
export function provideResize(resize: (size: WidgetSize) => void): void {
  setContext(RESIZE_KEY, resize);
}

/**
 * Switches this widget to another size (e.g. a medium widget's "Edit…"
 * opening the large one). `undefined` when the screen is shown on its own.
 */
export function useResize(): ((size: WidgetSize) => void) | undefined {
  return getContext<((size: WidgetSize) => void) | undefined>(RESIZE_KEY);
}

const MEMORY_KEY = Symbol('widget-memory');

/** Called by WidgetHost: what the screens of a widget share. */
export function provideWidgetMemory(): void {
  setContext(MEMORY_KEY, new KeptMap());
}

/**
 * What screens of this widget remember across size changes and the next
 * time it opens (e.g. the adapter picked in IP Config). Use keys starting
 * with the tool id.
 */
export function useWidgetMemory(): Map<string, unknown> {
  return getContext<Map<string, unknown> | undefined>(MEMORY_KEY) ?? new Map();
}
