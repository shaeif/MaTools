import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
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
 * The real widget window: each method calls a Tauri command in
 * app/src-tauri/src/widgets.rs, which acts on the window that called it.
 */
export class TauriWidgetWindow implements WidgetWindow {
  state(): Promise<WidgetState> {
    return invoke<WidgetState>('widget_state');
  }

  show(width: number, height: number): Promise<void> {
    return invoke('widget_show', { width, height });
  }

  setPinned(pinned: boolean): Promise<void> {
    return invoke('widget_set_pinned', { pinned });
  }

  changeSize(size: WidgetSize): Promise<void> {
    return invoke('widget_change_size', { size });
  }

  close(): Promise<void> {
    return invoke('widget_close');
  }

  openWidget(tool: string, size: WidgetSize): Promise<void> {
    return invoke('open_widget', { tool, size });
  }

  pickFolder(start?: string): Promise<string | null> {
    return invoke<string | null>('pick_folder', { start: start ?? null });
  }

  pickFile({ filter, extensions, start }: PickFile): Promise<string | null> {
    return invoke<string | null>('pick_file', { filter, extensions, start: start ?? null });
  }

  saveFile(file: SaveFile): Promise<string | null> {
    return invoke<string | null>('save_file', { ...file });
  }

  openDevice(open: DeviceOpen): Promise<void> {
    return invoke('open_device', { open });
  }

  openFolder(path: string): Promise<void> {
    return invoke('open_folder', { path });
  }

  openHostsFile(): Promise<void> {
    return invoke('open_hosts_file');
  }

  openServiceLog(): Promise<void> {
    return invoke('open_service_log');
  }

  openLogFolder(program: 'service' | 'app'): Promise<void> {
    return invoke('open_log_folder', { program });
  }

  openNpcapDownload(): Promise<void> {
    return invoke('open_npcap_download');
  }

  openLocationSettings(): Promise<void> {
    return invoke('open_location_settings');
  }

  openProjectPage(page: ProjectPage): Promise<void> {
    return invoke('open_project_page', { page });
  }

  availableUpdate(): Promise<AvailableUpdate | null> {
    return invoke<AvailableUpdate | null>('available_update');
  }

  onUpdateAvailable(listener: (update: AvailableUpdate) => void): () => void {
    const stop = listen<AvailableUpdate>('update-available', (event) => listener(event.payload));
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }

  installUpdate(): Promise<void> {
    return invoke('install_update');
  }

  setTheme(theme: ThemeChoice): Promise<void> {
    return invoke('set_theme', { theme });
  }

  setRestoreAtSignIn(on: boolean): Promise<void> {
    return invoke('set_restore_at_sign_in', { on });
  }

  onPreferencesChanged(listener: (preferences: Preferences) => void): () => void {
    const stop = listen<Preferences>('preferences-changed', (event) => listener(event.payload));
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }

  onFlash(listener: () => void): () => void {
    // Sent to this window only (emit_to in widgets.rs), so listen on it.
    const stop = getCurrentWebviewWindow().listen('widget-flash', () => listener());
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }
}
