import { describe, expect, it, vi } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';

describe('Toolbox', () => {
  it('is a widget titled Network Toolbox', () => {
    renderWidgetWindow(tools.toolbox, 'large');

    expect(screen.getByRole('region', { name: 'Network toolbox widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Network Toolbox' })).toBeInTheDocument();
  });

  it('tells a new user the tray icon hides and shows widgets, until dismissed', async () => {
    const user = userEvent.setup();
    localStorage.clear();
    const first = renderWidgetWindow(tools.toolbox, 'large');
    const tip = screen.getByRole('note');
    expect(tip).toHaveTextContent('Click the MaTools icon by the clock to hide or show widgets');
    expect(tip).toHaveTextContent('Ctrl+Alt+M');

    await user.click(within(tip).getByRole('button', { name: 'Got it' }));

    expect(screen.queryByRole('note')).not.toBeInTheDocument();
    first.unmount();
    renderWidgetWindow(tools.toolbox, 'large');
    expect(screen.queryByRole('note')).not.toBeInTheDocument();
  });

  it('leaves the service connection to About MaTools', async () => {
    const service = new FakeServiceClient({ state: 'connected', version: '1.2.3' });

    renderWidgetWindow(tools.toolbox, 'large', { service });

    await waitFor(() => expect(service.statusRequests).toBeGreaterThan(0));
    expect(screen.queryByText(/MaTools Service/)).toBeNull();
    expect(screen.getByRole('button', { name: 'About MaTools' })).toBeInTheDocument();
  });

  it('says the service is not running when it cannot connect', async () => {
    const service = new FakeServiceClient({ state: 'not_running' });

    renderWidgetWindow(tools.toolbox, 'large', { service });

    expect(await screen.findByText('MaTools Service is not running')).toBeInTheDocument();
  });

  it('shows a tile for every tool, in the order of the design', () => {
    renderWidgetWindow(tools.toolbox, 'large');

    const tiles = within(screen.getByRole('list', { name: 'Tools' })).getAllByRole('button');
    expect(tiles.map((tile) => tile.textContent?.trim())).toEqual([
      'IP Config',
      'DHCP Server',
      'IP Scanner',
      'Ping & Trace',
      'Port Check',
      'File Server',
      'Syslog',
      'Quick Actions',
      'Wake-on-LAN',
      'Extra IPs',
      'Subnet Calc',
      'DNS Lookup',
      'Traffic',
      'Wi-Fi',
      'Hosts File',
      'Speed Test',
      'Internet Sharing',
      'Neighbors CDP/LLDP',
      'Routing',
      'Packet Capture',
    ]);
  });

  it('leaves Internet Sharing out without the service', async () => {
    const service = new FakeServiceClient({ state: 'connected', version: '1.0.0', inApp: true });
    renderWidgetWindow(tools.toolbox, 'large', { service });

    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Internet Sharing' })).toBeNull(),
    );
    expect(screen.getByRole('button', { name: 'Routing' })).toBeInTheDocument();
  });

  it("opens a built tool's large widget", async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(tools.toolbox, 'large');

    await user.click(screen.getByRole('button', { name: 'Ping & Trace' }));

    expect(window.recordedOpens).toEqual([{ tool: 'ping', size: 'large' }]);
  });

  it('has every tool available, each opening its own widget', async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(tools.toolbox, 'large');
    const tiles = screen
      .getAllByRole('button')
      .filter((button) => button.closest('[role="list"], ul') !== null);

    expect(tiles.length).toBeGreaterThanOrEqual(18);
    for (const tile of tiles) {
      expect(tile).not.toHaveAttribute('aria-disabled', 'true');
    }

    await user.click(screen.getByRole('button', { name: 'Neighbors CDP/LLDP' }));
    expect(window.recordedOpens).toEqual([{ tool: 'neighbors', size: 'large' }]);
  });

  it('opens About MaTools from the link beside the service status', async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(tools.toolbox, 'large');

    await user.click(screen.getByRole('button', { name: 'About MaTools' }));

    expect(window.recordedOpens).toEqual([{ tool: 'about', size: 'large' }]);
  });

  it('marks tools whose server is running, and follows servers starting and stopping', async () => {
    const service = new FakeServiceClient();
    service.setServerRunning('dhcp', true);
    renderWidgetWindow(tools.toolbox, 'large', { service });
    const tile = (name: string) => screen.getByRole('button', { name });

    await vi.waitFor(() => expect(tile('DHCP Server')).toHaveAccessibleDescription(/Running/));
    expect(tile('Syslog')).not.toHaveAccessibleDescription(/Running/);

    service.setServerRunning('syslog', true);
    service.setServerRunning('dhcp', false);

    await vi.waitFor(() => expect(tile('Syslog')).toHaveAccessibleDescription(/Running/));
    expect(tile('DHCP Server')).not.toHaveAccessibleDescription(/Running/);
  });
});
