/**
 * Stands in for Windows' light/dark setting, which a widget window reads
 * through `matchMedia('(prefers-color-scheme: dark)')` (jsdom has no
 * matchMedia). Call `setDark` to pretend the user switched it.
 */
export function fakeColorScheme(dark: boolean) {
  const listeners = new Set<(event: MediaQueryListEvent) => void>();
  const query: MediaQueryList = {
    get matches() {
      return dark;
    },
    media: '(prefers-color-scheme: dark)',
    onchange: null,
    addEventListener: (_type: string, listener: (event: MediaQueryListEvent) => void) =>
      listeners.add(listener),
    removeEventListener: (_type: string, listener: (event: MediaQueryListEvent) => void) =>
      listeners.delete(listener),
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => true,
  } as MediaQueryList;
  window.matchMedia = (media: string) =>
    media === query.media ? query : ({ matches: false } as MediaQueryList);
  return {
    setDark(next: boolean) {
      dark = next;
      for (const listener of listeners) listener({ matches: next } as MediaQueryListEvent);
    },
  };
}
