import type { WidgetSize } from './widget-window';

/** Which widget a window shows, from its page address `#/w/<tool>/<size>`. */
export interface WidgetRoute {
  tool: string;
  size: WidgetSize;
}

const SIZES: readonly string[] = ['small', 'medium', 'large'];

/** Reads `#/w/<tool>/<size>`; anything else gives `undefined`. */
export function parseRoute(hash: string): WidgetRoute | undefined {
  const match = /^#\/w\/([a-z0-9-]+)\/([a-z]+)$/.exec(hash);
  if (!match || !SIZES.includes(match[2])) return undefined;
  return { tool: match[1], size: match[2] as WidgetSize };
}

/** The page address for a widget. Mirrors `widget_url` in app/src-tauri. */
export function routeHash(route: WidgetRoute): string {
  return `#/w/${route.tool}/${route.size}`;
}
