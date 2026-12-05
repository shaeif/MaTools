import { mount } from 'svelte';
import App from './App.svelte';
import { TauriServiceClient } from './lib/service/tauri-client';
import { TauriWidgetWindow } from './lib/window/tauri-window';
import { reportUiErrors } from './lib/window/ui-errors';
import { invoke } from '@tauri-apps/api/core';
import './app.css';

// Errors in the screen go to the app log (`app.YYYY-MM-DD.log`). A failed
// send is dropped: it must not become another error to report.
reportUiErrors(window, location.hash.replace(/^#\/w\//, '') || 'page', (message) => {
  invoke('log_ui_error', { message }).catch(() => {});
});

const app = mount(App, {
  target: document.getElementById('app')!,
  props: { client: new TauriServiceClient(), window: new TauriWidgetWindow() },
});

export default app;
