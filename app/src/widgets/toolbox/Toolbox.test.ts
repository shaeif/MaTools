import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { sampleTool } from '../../test/sample-tool';
import { tools } from '../registry';

// Only the Toolbox is built so far: pretend Ping & Trace is too, so its
// tile can be opened.
beforeAll(() => {
  tools.ping = { ...sampleTool, id: 'ping' };
});
afterAll(() => {
  delete tools.ping;
});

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

  it('shows a tile for every tool, in the order of the design', () => {
    renderWidgetWindow(tools.toolbox, 'large');

    const tiles = within(screen.getByRole('list', { name: 'Tools' })).getAllByRole('button');
    expect(tiles.map((tile) => tile.textContent?.trim())).toEqual([
      'IP Config',
      'DHCP Server',
      'IP Scanner',
      'Ping & Trace',
      'Port Check',
      'TFTP Server',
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
    ]);
  });

  it("opens a built tool's large widget", async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(tools.toolbox, 'large');

    await user.click(screen.getByRole('button', { name: 'Ping & Trace' }));

    expect(window.recordedOpens).toEqual([{ tool: 'ping', size: 'large' }]);
  });

  it('shows tools that are not built yet as unavailable, and does not open them', async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(tools.toolbox, 'large');
    const tile = screen.getByRole('button', { name: 'TFTP Server' });

    expect(tile).toHaveAttribute('aria-disabled', 'true');
    expect(tile).toHaveAccessibleDescription('Not available yet');
    expect(screen.getByRole('button', { name: 'Ping & Trace' })).not.toHaveAttribute(
      'aria-disabled',
      'true',
    );

    await user.click(tile);
    expect(window.recordedOpens).toEqual([]);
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
