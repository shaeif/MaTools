// The colours a widget card is drawn with, as CSS variables (`--card`,
// `--accent`, …). Light and dark come from the design (design/canvas,
// `theme()` in Main.dc.html); hover, danger and warning are the Windows 11
// Fluent values.

import type { Accent, Preferences } from './widget-window';

export type ThemeColours = Record<string, string>;

const light: ThemeColours = {
  card: '#FBFBFB',
  border: 'rgba(0, 0, 0, 0.08)',
  text: '#1B1B1B',
  sub: '#5D5D5D',
  ctrl: '#FFFFFF',
  'ctrl-border': '#E3E3E3',
  'ctrl-line': '#8A8A8A',
  seg: '#EDEDED',
  'seg-on': '#FFFFFF',
  chip: '#F0F0F0',
  hover: 'rgba(0, 0, 0, 0.04)',
  accent: '#005FB8',
  'on-accent': '#FFFFFF',
  'accent-text': '#004A90',
  soft: '#E6F0FA',
  ok: '#0F7B0F',
  'ok-text': '#0E6B0E',
  'ok-soft': '#DFF6DD',
  off: '#8A8A8A',
  danger: '#C42B1C',
  warning: '#9D5D00',
  'row-alt': '#F3F3F3',
  'bad-soft': '#FDE7E9',
  'bad-text': '#A4262C',
  'warn-soft': '#FFF4CE',
  'warn-text': '#5C4400',
  'plain-soft': '#EDEDED',
  /** Upload in graphs (download is the accent). */
  upload: '#C25E00',
};

const dark: ThemeColours = {
  card: '#2B2B2B',
  border: 'rgba(255, 255, 255, 0.08)',
  text: '#FFFFFF',
  sub: '#C8C8C8',
  ctrl: '#363636',
  'ctrl-border': '#454545',
  'ctrl-line': '#9A9A9A',
  seg: '#1F1F1F',
  'seg-on': '#3A3A3A',
  chip: '#363636',
  hover: 'rgba(255, 255, 255, 0.06)',
  accent: '#60CDFF',
  'on-accent': '#000000',
  'accent-text': '#99DDFF',
  soft: '#203645',
  ok: '#6CCB5F',
  'ok-text': '#8FDB84',
  'ok-soft': '#1F3A1C',
  off: '#9A9A9A',
  danger: '#FF99A4',
  warning: '#FCE100',
  'row-alt': 'rgba(255, 255, 255, 0.04)',
  'bad-soft': '#442726',
  'bad-text': '#FF99A4',
  'warn-soft': '#433519',
  'warn-text': '#FCE100',
  'plain-soft': '#3A3A3A',
  upload: '#F7A35C',
};

/** Whether the widget is drawn dark: the user's choice, else Windows'. */
export function isDark(preferences: Preferences, windowsDark: boolean): boolean {
  return preferences.theme === 'system' ? windowsDark : preferences.theme === 'dark';
}

function withAccent(colours: ThemeColours, accent: Accent | null, dark: boolean): ThemeColours {
  if (!accent) return colours;
  return dark
    ? { ...colours, accent: accent.dark, 'accent-text': accent.darkText }
    : { ...colours, accent: accent.light, 'accent-text': accent.lightText };
}

/** The card's colours for these preferences and the Windows light/dark setting. */
export function themeColours(preferences: Preferences, windowsDark: boolean): ThemeColours {
  const darkNow = isDark(preferences, windowsDark);
  return withAccent(darkNow ? dark : light, preferences.accent, darkNow);
}

/** `--name: value;` for each colour, for a `style` attribute. */
export function themeStyle(colours: ThemeColours): string {
  return Object.entries(colours)
    .map(([name, value]) => `--${name}: ${value};`)
    .join(' ');
}

/** Windows' light/dark setting, and a way to hear when it changes. */
export function watchWindowsDark(onchange: (dark: boolean) => void): {
  dark: boolean;
  stop: () => void;
} {
  const query = globalThis.matchMedia?.('(prefers-color-scheme: dark)');
  if (!query?.addEventListener) return { dark: false, stop: () => {} };
  const listener = (event: MediaQueryListEvent) => onchange(event.matches);
  query.addEventListener('change', listener);
  return {
    dark: query.matches,
    stop: () => query.removeEventListener('change', listener),
  };
}
