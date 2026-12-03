import { getContext, setContext } from 'svelte';
import type { WidgetWindow } from './widget-window';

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
