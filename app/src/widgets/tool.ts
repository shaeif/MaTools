import type { Component } from 'svelte';
import type { WidgetSize } from '../lib/window/widget-window';

/** One size of a tool's widget: the screen and its card size in CSS pixels. */
export interface WidgetScreen {
  component: Component;
  width: number;
  height: number;
}

/** A tool as the widget windows see it. Listed in ./registry.ts. */
export interface Tool {
  /** Name in the page address `#/w/<id>/<size>`, e.g. `ping`. */
  id: string;
  /** Title bar text, from the text catalogue. */
  title: string;
  /** Accessible name of the widget card, from the text catalogue. */
  label: string;
  /** 13 px white-on-accent icon in the title bar (an <svg> component). */
  icon: Component;
  /** Works without the MaTools Service, so its notices are not shown. */
  offline?: boolean;
  /** The sizes this tool has; at least one. */
  sizes: Partial<Record<WidgetSize, WidgetScreen>>;
}
