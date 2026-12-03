import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { screen } from '@testing-library/svelte';
import Toolbox from './Toolbox.svelte';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidget } from '../../test/render-widget';

describe('Toolbox', () => {
  it('shows the service version when connected', async () => {
    const service = new FakeServiceClient({ state: 'connected', version: '1.2.3' });

    renderWidget(Toolbox, { service });

    expect(await screen.findByText('Connected to MaTools Service v1.2.3')).toBeInTheDocument();
  });

  it('says the service is not running when it cannot connect', async () => {
    const service = new FakeServiceClient({ state: 'not_running' });

    renderWidget(Toolbox, { service });

    expect(await screen.findByText('MaTools Service is not running')).toBeInTheDocument();
  });

  describe('while open', () => {
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => vi.useRealTimers());

    it('notices when the service stops and starts again', async () => {
      const service = new FakeServiceClient({ state: 'connected', version: '1.2.3' });
      renderWidget(Toolbox, { service });
      await vi.waitFor(() => screen.getByText('Connected to MaTools Service v1.2.3'));

      service.setStopped();
      await vi.advanceTimersByTimeAsync(5_000);
      expect(screen.getByText('MaTools Service is not running')).toBeInTheDocument();

      service.setRunning('1.2.4');
      await vi.advanceTimersByTimeAsync(5_000);
      expect(screen.getByText('Connected to MaTools Service v1.2.4')).toBeInTheDocument();
    });
  });
});
