import type {
  AvailableUpdate,
  DeviceOpen,
  PickFile,
  Preferences,
  ProjectPage,
  SaveFile,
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
  private flashListeners = new Set<() => void>();

  /** Every `show(width, height)` call, in order. */
  recordedShows: { width: number; height: number }[] = [];
  recordedPins: boolean[] = [];
  recordedSizes: WidgetSize[] = [];
  recordedOpens: { tool: string; size: WidgetSize }[] = [];
  recordedCloses = 0;
  /** Every folder shown in File Explorer, in order. */
  recordedOpenedFolders: string[] = [];
  hostsFileOpens = 0;
  npcapDownloadOpens = 0;
  /** How often Windows' location settings were opened. */
  locationSettingsOpens = 0;
  serviceLogOpens = 0;
  recordedLogFolders: ('service' | 'app')[] = [];
  /** Every project page opened in the browser, in order. */
  recordedProjectPages: ProjectPage[] = [];
  /** How many times installing the update was asked for. */
  updateInstalls = 0;
  private update: AvailableUpdate | null = null;
  private updateListeners = new Set<(update: AvailableUpdate) => void>();
  private installProblem: string | null = null;
  recordedDeviceOpens: DeviceOpen[] = [];
  /** Where each folder picker started. */
  recordedFolderPicks: (string | undefined)[] = [];
  recordedFilePicks: PickFile[] = [];
  private pickedFile: string | null = null;
  private picked: string | null = null;
  /** Every file saved, in order. */
  recordedSaves: SaveFile[] = [];
  private savePath: string | null = 'C:\\Users\\tech\\Documents\\saved.csv';

  constructor(scene: { pinned?: boolean; preferences?: Partial<Preferences> } = {}) {
    this.pinned = scene.pinned ?? false;
    this.preferences = {
      theme: 'system',
      restoreAtSignIn: true,
      accent: null,
      ...scene.preferences,
    };
  }

  /** The folder the technician will choose in the folder picker (`null`: cancel). */
  setPickedFolder(folder: string | null): void {
    this.picked = folder;
  }

  async pickFolder(start?: string): Promise<string | null> {
    this.recordedFolderPicks.push(start);
    return this.picked;
  }

  /** The file the technician will choose (`null`: cancel). */
  setPickedFile(path: string | null): void {
    this.pickedFile = path;
  }

  async pickFile(choice: PickFile): Promise<string | null> {
    this.recordedFilePicks.push(choice);
    return this.pickedFile;
  }

  /** Where the technician will save files (`null`: cancel). */
  setSavePath(path: string | null): void {
    this.savePath = path;
  }

  async saveFile(file: SaveFile): Promise<string | null> {
    if (this.savePath === null) return null;
    this.recordedSaves.push(file);
    return this.savePath;
  }

  async openDevice(open: DeviceOpen): Promise<void> {
    this.recordedDeviceOpens.push(open);
  }

  async openFolder(path: string): Promise<void> {
    this.recordedOpenedFolders.push(path);
  }

  async openHostsFile(): Promise<void> {
    this.hostsFileOpens += 1;
  }

  async openServiceLog(): Promise<void> {
    this.serviceLogOpens += 1;
  }

  async openLogFolder(program: 'service' | 'app'): Promise<void> {
    this.recordedLogFolders.push(program);
  }

  async openNpcapDownload(): Promise<void> {
    this.npcapDownloadOpens += 1;
  }

  async openLocationSettings(): Promise<void> {
    this.locationSettingsOpens += 1;
  }

  async openProjectPage(page: ProjectPage): Promise<void> {
    this.recordedProjectPages.push(page);
  }

  /** The daily check already found this version. */
  setUpdate(update: AvailableUpdate | null): void {
    this.update = update;
  }

  /** Pretends the daily check just found a newer version. */
  announceUpdate(update: AvailableUpdate): void {
    this.update = update;
    for (const listener of this.updateListeners) listener(update);
  }

  /** Installing will fail with this message. */
  failInstall(problem: string): void {
    this.installProblem = problem;
  }

  async availableUpdate(): Promise<AvailableUpdate | null> {
    return this.update;
  }

  onUpdateAvailable(listener: (update: AvailableUpdate) => void): () => void {
    this.updateListeners.add(listener);
    return () => this.updateListeners.delete(listener);
  }

  async installUpdate(): Promise<void> {
    this.updateInstalls += 1;
    if (this.installProblem) throw new Error(this.installProblem);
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

  /** The widget is opened again while already open. */
  flash(): void {
    for (const listener of this.flashListeners) listener();
  }

  onFlash(listener: () => void): () => void {
    this.flashListeners.add(listener);
    return () => this.flashListeners.delete(listener);
  }
}
