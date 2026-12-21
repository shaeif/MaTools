import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeWidgetWindow } from './fake-window';
import { FakeServiceClient } from '../service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { sampleTool } from '../../test/sample-tool';

describe('Widget window', () => {
  it('shows the tool in a card with its title and fits the window to it', async () => {
    const { window } = renderWidgetWindow(sampleTool, 'large');

    expect(screen.getByRole('region', { name: 'Sample widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Sample' })).toBeInTheDocument();
    expect(screen.getByText('Large sample screen')).toBeInTheDocument();
    await vi.waitFor(() => expect(window.recordedShows).toEqual([{ width: 376, height: 300 }]));
  });

  it('fills its window when dragged bigger, but never gets smaller than its size', () => {
    renderWidgetWindow(sampleTool, 'large');

    const card = screen.getByRole('region', { name: 'Sample widget' });
    expect(card.style.width).toBe('100vw');
    expect(card.style.height).toBe('100vh');
    expect(card.style.minWidth).toBe('376px');
    expect(card.style.minHeight).toBe('300px');
  });

  it('keeps the widget on top when pinned, and stops when unpinned', async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(sampleTool, 'large', {
      window: new FakeWidgetWindow({ pinned: true }),
    });
    const pin = await screen.findByRole('button', { name: 'Keep on top', pressed: true });

    await user.click(pin);
    expect(pin).toHaveAttribute('aria-pressed', 'false');
    await user.click(pin);

    expect(window.recordedPins).toEqual([false, true]);
    expect(pin).toHaveAttribute('aria-pressed', 'true');
  });

  describe('when the MaTools Service is not running', () => {
    it('says so inside the widget and blocks changes', async () => {
      renderWidgetWindow(sampleTool, 'large', {
        service: new FakeServiceClient({ state: 'not_running' }),
      });

      expect(await screen.findByText('MaTools Service is not running')).toBeInTheDocument();
      expect(screen.getByRole('button', { name: 'Apply sample' })).toBeDisabled();
    });

    it('starts the service when asked and clears the notice once it answers', async () => {
      const user = userEvent.setup();
      const service = new FakeServiceClient({ state: 'not_running' });
      service.setStartWorks(true);
      renderWidgetWindow(sampleTool, 'large', { service });

      await user.click(await screen.findByRole('button', { name: 'Start MaTools Service' }));

      expect(service.recordedStarts).toBe(1);
      await vi.waitFor(() =>
        expect(screen.queryByText('MaTools Service is not running')).not.toBeInTheDocument(),
      );
      expect(screen.getByRole('button', { name: 'Apply sample' })).toBeEnabled();
    });

    it('explains when the service could not be started', async () => {
      const user = userEvent.setup();
      const service = new FakeServiceClient({ state: 'not_running' });
      service.setStartWorks(false);
      renderWidgetWindow(sampleTool, 'large', { service });

      await user.click(await screen.findByRole('button', { name: 'Start MaTools Service' }));

      expect(
        await screen.findByText(
          'MaTools could not start the MaTools Service. Try reinstalling MaTools.',
        ),
      ).toBeInTheDocument();
    });
  });

  describe('when this Windows account needs an administrator to approve it', () => {
    const changesThePc = { ...sampleTool, approval: 'all' as const };

    function standardAccount() {
      const service = new FakeServiceClient();
      service.setPermission('not_approved');
      return service;
    }

    it('says so and blocks changes in a tool whose every change needs approval', async () => {
      renderWidgetWindow(changesThePc, 'large', { service: standardAccount() });

      expect(
        await screen.findByText('This Windows account can’t change the PC yet'),
      ).toBeInTheDocument();
      expect(screen.getByRole('button', { name: 'Apply sample' })).toBeDisabled();
    });

    it('only says so in a tool where some actions need approval', async () => {
      renderWidgetWindow({ ...sampleTool, approval: 'some' }, 'large', {
        service: standardAccount(),
      });

      expect(
        await screen.findByText(
          'Some actions here change the PC: an administrator approves this account once.',
        ),
      ).toBeInTheDocument();
      expect(screen.getByRole('button', { name: 'Apply sample' })).toBeEnabled();
    });

    it('says nothing in a tool that only reads', async () => {
      const service = standardAccount();
      renderWidgetWindow(sampleTool, 'large', { service });

      await vi.waitFor(() =>
        expect(screen.getByRole('button', { name: 'Apply sample' })).toBeEnabled(),
      );
      expect(screen.queryByText('This Windows account can’t change the PC yet')).toBeNull();
    });

    it('asks for approval and allows changes once approved', async () => {
      const user = userEvent.setup();
      const service = standardAccount();
      renderWidgetWindow(changesThePc, 'large', { service });

      await user.click(await screen.findByRole('button', { name: 'Approve…' }));

      expect(service.recordedApprovals).toBe(1);
      await vi.waitFor(() =>
        expect(screen.queryByText('This Windows account can’t change the PC yet')).toBeNull(),
      );
      expect(screen.getByRole('button', { name: 'Apply sample' })).toBeEnabled();
    });

    it('explains when nobody approved it, and keeps blocking changes', async () => {
      const user = userEvent.setup();
      const service = standardAccount();
      service.setApprovalResult('cancelled');
      renderWidgetWindow(changesThePc, 'large', { service });

      await user.click(await screen.findByRole('button', { name: 'Approve…' }));

      expect(
        await screen.findByText('It was not approved in the Windows prompt.'),
      ).toBeInTheDocument();
      expect(screen.getByRole('button', { name: 'Apply sample' })).toBeDisabled();
    });

    it('says whom to ask when Windows could not approve it', async () => {
      const user = userEvent.setup();
      const service = standardAccount();
      service.setApprovalResult('failed');
      renderWidgetWindow(changesThePc, 'large', { service });

      await user.click(await screen.findByRole('button', { name: 'Approve…' }));

      expect(
        await screen.findByText(/Ask your IT administrator to add it to Network Configuration/),
      ).toBeInTheDocument();
    });
  });

  it('blocks changes while the service is a different version', async () => {
    renderWidgetWindow(sampleTool, 'large', {
      service: new FakeServiceClient({
        state: 'version_mismatch',
        version: '0.9.0',
        appVersion: '1.0.0',
      }),
    });

    expect(
      await screen.findByText('MaTools Service v0.9.0 does not match this app (v1.0.0)'),
    ).toBeInTheDocument();
    expect(screen.getByText('Changes are blocked until both are updated.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Apply sample' })).toBeDisabled();
  });

  it('flashes its border when opened again while already open', async () => {
    const { window } = renderWidgetWindow(sampleTool, 'large');
    const card = screen.getByRole('region', { name: 'Sample widget' });
    expect(card).not.toHaveAttribute('data-flash');

    window.flash();

    await vi.waitFor(() => expect(card).toHaveAttribute('data-flash'));
  });

  describe('while open', () => {
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => {
      vi.useRealTimers();
      setHidden(false);
    });

    function setHidden(hidden: boolean) {
      Object.defineProperty(document, 'visibilityState', {
        configurable: true,
        get: () => (hidden ? 'hidden' : 'visible'),
      });
      document.dispatchEvent(new Event('visibilitychange'));
    }

    it('stops checking the service while hidden, and checks again when shown', async () => {
      const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
      renderWidgetWindow(sampleTool, 'large', { service });
      await vi.advanceTimersByTimeAsync(100);

      setHidden(true);
      const whenHidden = service.statusRequests;
      await vi.advanceTimersByTimeAsync(30_000);
      expect(service.statusRequests).toBe(whenHidden);

      setHidden(false);
      await vi.advanceTimersByTimeAsync(100);
      expect(service.statusRequests).toBe(whenHidden + 1);
    });

    it('notices when the service stops and starts again', async () => {
      const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
      renderWidgetWindow(sampleTool, 'large', { service });
      await vi.waitFor(() =>
        expect(screen.getByRole('button', { name: 'Apply sample' })).toBeEnabled(),
      );

      service.setStopped();
      await vi.advanceTimersByTimeAsync(5_000);
      expect(screen.getByText('MaTools Service is not running')).toBeInTheDocument();

      service.setRunning('1.0.0');
      await vi.advanceTimersByTimeAsync(5_000);
      expect(screen.queryByText('MaTools Service is not running')).not.toBeInTheDocument();
    });
  });
});
