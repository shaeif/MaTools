// What a widget can ask of its own desktop window and of the desktop app.
//
// Screens never call Tauri directly: WidgetHost gets a WidgetWindow from
// context (see ./context.ts). The real one (./tauri-window.ts) goes through
// the Rust side of the app; tests use FakeWidgetWindow (./fake-window.ts).

export type WidgetSize = 'small' | 'medium' | 'large';

/** How widgets are coloured: follow Windows, or the user's override. */
export type ThemeChoice = 'system' | 'light' | 'dark';

/** Accent shades from Windows, as `#rrggbb`. Mirrors `Accent` in crates/desktop. */
export interface Accent {
  light: string;
  lightText: string;
  dark: string;
  darkText: string;
}

/** The signed-in user's choices, shared by every widget. */
export interface Preferences {
  theme: ThemeChoice;
  restoreAtSignIn: boolean;
  /** The Windows accent colour; `null` uses the design's blue. */
  accent: Accent | null;
}

/** A file a widget offers to save, e.g. a CSV export. */
export interface SaveFile {
  /** Suggested file name, e.g. `ip-scan.csv`. */
  name: string;
  /** What the type is called in the dialog, e.g. `CSV`. */
  filter: string;
  /** Its extension without the dot, e.g. `csv`. */
  extension: string;
  contents: string;
}

/** Which files to choose from. */
export interface PickFile {
  /** What the type is called in the dialog, e.g. `Capture files`. */
  filter: string;
  /** Without the dot, e.g. `pcap`. */
  extensions: string[];
  /** The folder to start in, if it exists. */
  start?: string;
}

/** A found device to open: its web page, an SSH session or Remote Desktop. */
export type DeviceOpen =
  | { kind: 'browser'; address: string; port: number; secure: boolean }
  | { kind: 'ssh'; address: string }
  | { kind: 'rdp'; address: string };

/** A newer MaTools found on GitHub. */
export interface AvailableUpdate {
  version: string;
  /** The release notes, if any. */
  notes: string | null;
}

export interface WidgetState {
  /** Kept on top of other windows. */
  pinned: boolean;
  preferences: Preferences;
}

export interface WidgetWindow {
  /** This widget's pinned state and the user's preferences. */
  state(): Promise<WidgetState>;
  /** Fits the window to the widget's card (in CSS pixels) and shows it. */
  show(width: number, height: number): Promise<void>;
  setPinned(pinned: boolean): Promise<void>;
  /** Remembers the widget's new size (the screen itself switches to it). */
  changeSize(size: WidgetSize): Promise<void>;
  /** Closes this widget. Servers keep running. */
  close(): Promise<void>;
  /** Opens a new widget for a tool. */
  openWidget(tool: string, size: WidgetSize): Promise<void>;
  setTheme(theme: ThemeChoice): Promise<void>;
  /**
   * Asks the technician to choose a folder, starting in `start` if it
   * exists. Resolves with its path, or `null` if they cancelled.
   */
  pickFolder(start?: string): Promise<string | null>;
  /** Asks the technician to choose a file. Resolves with its path, or `null`
   * if they cancelled. */
  pickFile(choice: PickFile): Promise<string | null>;
  /**
   * Asks where to save a file, suggesting `file.name`, and writes
   * `file.contents` there. Resolves with the path written, or `null` if
   * they cancelled; rejects if it could not be written.
   */
  saveFile(file: SaveFile): Promise<string | null>;
  /** Opens a device in the browser, an SSH session or Remote Desktop. */
  openDevice(open: DeviceOpen): Promise<void>;
  /** Shows a folder in File Explorer. Rejects if it doesn't exist. */
  openFolder(path: string): Promise<void>;
  /** Opens the hosts file in Notepad. */
  openHostsFile(): Promise<void>;
  /** Opens the MaTools Service's newest log in Notepad (or its log folder).
   * Rejects if the service has no logs yet. */
  openServiceLog(): Promise<void>;
  /** Shows the service's or this app's log folder (every day's log and the
   * crash reports) in File Explorer. Rejects if there are no logs yet. */
  openLogFolder(program: 'service' | 'app'): Promise<void>;
  /** Opens Npcap's official download page in the browser. */
  openNpcapDownload(): Promise<void>;
  /** Opens Windows' settings for which apps may use the location. */
  openLocationSettings(): Promise<void>;
  /** Opens one of the project's own pages (About MaTools) in the browser. */
  openProjectPage(page: ProjectPage): Promise<void>;
  setRestoreAtSignIn(on: boolean): Promise<void>;
  /** The newer version found by the daily check, if any. */
  availableUpdate(): Promise<AvailableUpdate | null>;
  /** Calls `listener` when the daily check finds a newer version. Returns a
   * function that stops listening. */
  onUpdateAvailable(listener: (update: AvailableUpdate) => void): () => void;
  /**
   * Downloads and installs the newer version. The setup program restarts
   * the MaTools Service and the app; rejects if it could not be installed.
   */
  installUpdate(): Promise<void>;
  /**
   * Calls `listener` whenever the preferences change: in any widget, or the
   * Windows accent colour. Returns a function that stops listening.
   */
  onPreferencesChanged(listener: (preferences: Preferences) => void): () => void;
  /**
   * Calls `listener` when this widget was opened again while already open
   * and was brought to the front. Returns a function that stops listening.
   */
  onFlash(listener: () => void): () => void;
}

/** The project's own pages; the app knows their addresses. */
export type ProjectPage = 'website' | 'author' | 'source' | 'issues' | 'privacy' | 'licence';
