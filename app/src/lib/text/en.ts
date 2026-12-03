// The English text catalogue: every word the user can see.
//
// Grouped by widget, then shared areas. Use GLOSSARY.md terms. Text with
// values is a function taking them.
//
// The tray icon's menu is drawn by the Rust side of the app before any
// widget opens, so its text lives in tray.en.json, which both sides read.

import tray from './tray.en.json';

export const en = {
  tray,
  service: {
    connecting: 'Connecting to MaTools Service…',
    connected: (version: string) => `Connected to MaTools Service v${version}`,
    notRunning: 'MaTools Service is not running',
    notRunningHint: 'Network changes and servers are unavailable until it is started.',
    start: 'Start MaTools Service',
    starting: 'Starting…',
    startFailed: 'MaTools could not start the MaTools Service. Try reinstalling MaTools.',
    versionMismatch: (serviceVersion: string, appVersion: string) =>
      `MaTools Service v${serviceVersion} does not match this app (v${appVersion})`,
    versionMismatchHint: 'Changes are blocked until both are updated.',
  },
  widget: {
    keepOnTop: 'Keep on top',
    moreOptions: 'More options',
    options: 'Widget options',
    size: 'Size',
    sizes: { small: 'Small', medium: 'Medium', large: 'Large' },
    theme: 'Theme',
    themes: { system: 'Match Windows', light: 'Light', dark: 'Dark' },
    restoreAtSignIn: 'Restore widgets at sign-in',
    close: 'Close widget',
  },
  toolbox: {
    title: 'Network Toolbox',
    widgetLabel: 'Network toolbox widget',
  },
};

export type TextCatalogue = typeof en;
