import type {
  Preferences,
  ThemeChoice,
  WidgetSize,
  WidgetState,
  WidgetWindow,
} from './widget-window';

/**
 * A scriptable stand-in for the widget's desktop window, for screen tests.
 *
 * Set the scene with the constructor and `set...` methods; read what the
 * screen asked for from the `recorded...` fields.
 */
export class FakeWidgetWindow implements WidgetWindow {
  private pinned: boolean;
  private preferences: Preferences;
  private listeners = new Set<(preferences: Preferences) => void>();

  /** Every `show(width, height)` call, in order. */
  recordedShows: { width: number; height: number }[] = [];
  recordedPins: boolean[] = [];
  recordedSizes: WidgetSize[] = [];
  recordedOpens: { tool: string; size: WidgetSize }[] = [];
  recordedCloses = 0;

  constructor(scene: { pinned?: boolean; preferences?: Partial<Preferences> } = {}) {
    this.pinned = scene.pinned ?? false;
    this.preferences = {
      theme: 'system',
      restoreAtSignIn: true,
      accent: null,
      ...scene.preferences,
    };
  }

  /** Pretends the preferences changed elsewhere (another widget, or Windows). */
  setPreferences(change: Partial<Preferences>): void {
    this.preferences = { ...this.preferences, ...change };
    for (const listener of this.listeners) listener(this.preferences);
  }

  async state(): Promise<WidgetState> {
    return { pinned: this.pinned, preferences: this.preferences };
  }

  async show(width: number, height: number): Promise<void> {
    this.recordedShows.push({ width, height });
  }

  async setPinned(pinned: boolean): Promise<void> {
    this.pinned = pinned;
    this.recordedPins.push(pinned);
  }

  async changeSize(size: WidgetSize): Promise<void> {
    this.recordedSizes.push(size);
  }

  async close(): Promise<void> {
    this.recordedCloses += 1;
  }

  async openWidget(tool: string, size: WidgetSize): Promise<void> {
    this.recordedOpens.push({ tool, size });
  }

  async setTheme(theme: ThemeChoice): Promise<void> {
    this.setPreferences({ theme });
  }

  async setRestoreAtSignIn(on: boolean): Promise<void> {
    this.setPreferences({ restoreAtSignIn: on });
  }

  onPreferencesChanged(listener: (preferences: Preferences) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }
}
