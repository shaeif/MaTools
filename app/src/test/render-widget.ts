import { render } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { serviceClientContext } from '../lib/service/context';
import { FakeServiceClient } from '../lib/service/fake-client';
import { serviceStateContext, ServiceState } from '../lib/service/state.svelte';
import { widgetWindowContext } from '../lib/window/context';
import { FakeWidgetWindow } from '../lib/window/fake-window';
import WidgetHost from '../lib/window/WidgetHost.svelte';
import type { WidgetSize } from '../lib/window/widget-window';
import type { Tool } from '../widgets/tool';

interface Fakes {
  service?: FakeServiceClient;
  window?: FakeWidgetWindow;
}

/**
 * Renders one widget screen on its own (no title bar or window), wired to a
 * fake service. `serviceState` is what the window would report (connected
 * by default). Returns the fakes so the test can change what they say.
 */
export function renderWidget(
  widget: Component,
  options: Fakes & { serviceState?: ServiceState } = {},
) {
  const service = options.service ?? new FakeServiceClient();
  const window = options.window ?? new FakeWidgetWindow();
  const state =
    options.serviceState ?? new ServiceState({ state: 'connected', version: '0.0.0' });
  const context = serviceClientContext(service);
  context.set(...widgetWindowContext(window));
  context.set(...serviceStateContext(state));
  const result = render(widget, { context });
  return { ...result, service, window };
}

/**
 * Renders a whole widget window the way the app does: title bar, service
 * notices, theme and the tool's screen at `size`.
 */
export function renderWidgetWindow(tool: Tool, size: WidgetSize, options: Fakes = {}) {
  const service = options.service ?? new FakeServiceClient();
  const window = options.window ?? new FakeWidgetWindow();
  const context = serviceClientContext(service);
  context.set(...widgetWindowContext(window));
  const result = render(WidgetHost, { props: { tool, size }, context });
  return { ...result, service, window };
}
