import { describe, expect, it } from 'vitest';
import { screen } from '@testing-library/svelte';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';

describe('Toolbox', () => {
  it('is a widget titled Network Toolbox', () => {
    renderWidgetWindow(tools.toolbox, 'large');

    expect(screen.getByRole('region', { name: 'Network toolbox widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Network Toolbox' })).toBeInTheDocument();
  });

  it('shows the service version when connected', async () => {
    const service = new FakeServiceClient({ state: 'connected', version: '1.2.3' });

    renderWidgetWindow(tools.toolbox, 'large', { service });

    expect(await screen.findByText('Connected to MaTools Service v1.2.3')).toBeInTheDocument();
  });

  it('says the service is not running when it cannot connect', async () => {
    const service = new FakeServiceClient({ state: 'not_running' });

    renderWidgetWindow(tools.toolbox, 'large', { service });

    expect(await screen.findByText('MaTools Service is not running')).toBeInTheDocument();
  });
});
