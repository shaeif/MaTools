import { afterEach, describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import App from './App.svelte';
import { FakeServiceClient } from './lib/service/fake-client';
import { FakeWidgetWindow } from './lib/window/fake-window';

function openPage(hash: string) {
  window.location.hash = hash;
  const widgetWindow = new FakeWidgetWindow();
  render(App, { props: { client: new FakeServiceClient(), window: widgetWindow } });
  return widgetWindow;
}

describe('A widget window page', () => {
  afterEach(() => {
    window.location.hash = '';
  });

  it('shows the widget named in its address', () => {
    openPage('#/w/toolbox/large');

    expect(screen.getByRole('region', { name: 'Network toolbox widget' })).toBeInTheDocument();
  });

  it('shows the Toolbox when the address names no known widget', () => {
    openPage('#/w/no-such-tool/large');

    expect(screen.getByRole('region', { name: 'Network toolbox widget' })).toBeInTheDocument();
  });
});
