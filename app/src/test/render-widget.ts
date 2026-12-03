import { render } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { serviceClientContext } from '../lib/service/context';
import { FakeServiceClient } from '../lib/service/fake-client';

/**
 * Renders a widget screen the way the app does, wired to a fake service.
 * Returns the fake so the test can change what the service says.
 */
export function renderWidget(
  widget: Component,
  options: { service?: FakeServiceClient } = {},
) {
  const service = options.service ?? new FakeServiceClient();
  const result = render(widget, { context: serviceClientContext(service) });
  return { ...result, service };
}
