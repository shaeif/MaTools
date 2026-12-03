// The English text catalogue: every word the user can see.
//
// Grouped by widget, then shared areas. Use GLOSSARY.md terms. Text with
// values is a function taking them.

export const en = {
  service: {
    connecting: 'Connecting to MaTools Service…',
    connected: (version: string) => `Connected to MaTools Service v${version}`,
    notRunning: 'MaTools Service is not running',
    notRunningHint: 'Network changes and servers are unavailable until it is started.',
  },
  widget: {
    keepOnTop: 'Keep on top',
  },
  toolbox: {
    title: 'Network Toolbox',
    widgetLabel: 'Network toolbox widget',
  },
};

export type TextCatalogue = typeof en;
