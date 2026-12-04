import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';

const update = { version: '0.2.0', notes: 'Faster scans.' };

function open(found: typeof update | null = update) {
  const service = new FakeServiceClient({ state: 'connected', version: '0.1.0' });
  const window = new FakeWidgetWindow();
  window.setUpdate(found);
  renderWidgetWindow(tools.toolbox, 'large', { service, window });
  return { service, window, user: userEvent.setup() };
}

const updateButton = () => screen.findByRole('button', { name: 'Update available: MaTools 0.2.0' });

describe('Toolbox: updates', () => {
  it('shows nothing when MaTools is up to date', async () => {
    open(null);

    await screen.findByText('Connected to MaTools Service v0.1.0');
    expect(screen.queryByText(/Update available/)).not.toBeInTheDocument();
  });

  it('shows "Update available" when the daily check found a newer version', async () => {
    open();

    expect(await updateButton()).toBeInTheDocument();
  });

  it('shows a newer version found while it is open', async () => {
    const { window } = open(null);
    await screen.findByText('Connected to MaTools Service v0.1.0');

    window.announceUpdate(update);

    expect(await updateButton()).toBeInTheDocument();
  });

  it('installs only after the technician confirms, naming the servers interrupted', async () => {
    const { service, window, user } = open();
    service.setServerRunning('dhcp', true);
    service.setServerRunning('syslog', true);

    await user.click(await updateButton());

    const confirm = await screen.findByRole('group', { name: 'Install MaTools 0.2.0' });
    expect(confirm).toHaveTextContent(
      'The MaTools Service restarts, briefly interrupting: DHCP Server, Syslog.',
    );
    expect(window.updateInstalls).toBe(0);

    await user.click(screen.getByRole('button', { name: 'Install and restart' }));

    expect(window.updateInstalls).toBe(1);
    expect(await screen.findByRole('status', { name: 'Update' })).toHaveTextContent(
      'Installing MaTools 0.2.0…',
    );
  });

  it('says Windows asks for permission to install', async () => {
    const { user } = open();

    await user.click(await updateButton());

    expect(await screen.findByRole('group', { name: 'Install MaTools 0.2.0' })).toHaveTextContent(
      'Windows asks for permission, as when MaTools was installed.',
    );
  });

  it('says no server is interrupted when none is running', async () => {
    const { user } = open();

    await user.click(await updateButton());

    expect(await screen.findByRole('group', { name: 'Install MaTools 0.2.0' })).toHaveTextContent(
      'No servers are running, so nothing is interrupted.',
    );
  });

  it('can be put off', async () => {
    const { window, user } = open();
    await user.click(await updateButton());

    await user.click(await screen.findByRole('button', { name: 'Not now' }));

    expect(screen.queryByRole('group', { name: 'Install MaTools 0.2.0' })).not.toBeInTheDocument();
    expect(await updateButton()).toBeInTheDocument();
    expect(window.updateInstalls).toBe(0);
  });

  it('says when the update could not be installed', async () => {
    const { window, user } = open();
    window.failInstall('the download was interrupted');
    await user.click(await updateButton());

    await user.click(await screen.findByRole('button', { name: 'Install and restart' }));

    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent(
        'The update could not be installed: the download was interrupted',
      ),
    );
    expect(await updateButton()).toBeInTheDocument();
  });
});
