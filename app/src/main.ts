import { mount } from 'svelte';
import App from './App.svelte';
import { TauriServiceClient } from './lib/service/tauri-client';
import './app.css';

const app = mount(App, {
  target: document.getElementById('app')!,
  props: { client: new TauriServiceClient() },
});

export default app;
