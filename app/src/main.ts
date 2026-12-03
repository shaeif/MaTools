import { mount } from 'svelte';
import App from './App.svelte';
import { TauriServiceClient } from './lib/service/tauri-client';
import { TauriWidgetWindow } from './lib/window/tauri-window';
import './app.css';

const app = mount(App, {
  target: document.getElementById('app')!,
  props: { client: new TauriServiceClient(), window: new TauriWidgetWindow() },
});

export default app;
