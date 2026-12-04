import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { FIX, type Fix, type FixReply } from './quick';

function connected() {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(FIX, ({ fix }: { fix: Fix }): FixReply => ({
    fix,
    adapters: fix === 'renew_dhcp' ? ['Ethernet', 'Wi-Fi'] : [],
    restart_needed: fix === 'reset_network',
  }));
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.quick, 'large', { service });
}

const fixes = (service: FakeServiceClient) =>
  service.recordedRequests.filter((r) => r.method === FIX).map((r) => r.params);

const status = () => screen.getByRole('status').textContent?.replace(/\s+/g, ' ').trim();

describe('Quick Actions: fix network', () => {
  it('is a widget titled Quick Actions', () => {
    open(connected());

    expect(screen.getByRole('region', { name: 'Quick Actions widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Quick Actions' })).toBeInTheDocument();
  });

  it.each([
    ['Flush DNS', 'flush_dns', 'DNS cache flushed'],
    ['Clear ARP cache', 'clear_arp', 'ARP cache cleared'],
    ['Release / renew', 'renew_dhcp', 'New address from DHCP for Ethernet, Wi-Fi'],
  ])('%s runs in one click and reports the result inline', async (name, fix, said) => {
    const service = connected();
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: new RegExp(`^${name}`) }));

    await waitFor(() => expect(status()).toMatch(new RegExp(`^${said} · \\d\\d:\\d\\d$`)));
    expect(fixes(service)).toEqual([{ fix }]);
  });

  it('reports a fix that failed', async () => {
    const service = connected();
    service.respond(FIX, () => {
      throw new ServiceError('fix_failed', 'access denied');
    });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: /^Flush DNS/ }));

    await waitFor(() =>
      expect(status()).toMatch(/^That did not work\. Details are in the MaTools Service log\./),
    );
  });

  it('names the adapters that could not be renewed', async () => {
    const service = connected();
    service.respond(FIX, () => {
      throw new ServiceError('renew_failed', 'Wi-Fi: the DHCP server did not answer');
    });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: /^Release \/ renew/ }));

    await waitFor(() =>
      expect(status()).toMatch(
        /^Not every adapter got a new address: Wi-Fi: the DHCP server did not answer/,
      ),
    );
  });

  it('asks before resetting the network and warns that a restart is needed', async () => {
    const service = connected();
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: /^Reset network/ }));

    const ask = screen.getByRole('alertdialog', { name: 'Reset the network settings?' });
    expect(ask).toHaveTextContent('The PC must restart to finish.');
    expect(fixes(service)).toEqual([]);

    await userEvent.click(screen.getByRole('button', { name: 'Reset network' }));

    await waitFor(() =>
      expect(status()).toMatch(/^Network reset\. Restart the PC to finish\. · \d\d:\d\d$/),
    );
    expect(fixes(service)).toEqual([{ fix: 'reset_network' }]);
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  });

  it('does nothing when the reset is cancelled', async () => {
    const service = connected();
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: /^Reset network/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));

    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
    expect(fixes(service)).toEqual([]);
  });

  it('cannot run fixes while the service is not running', () => {
    open(new FakeServiceClient({ state: 'not_running' }));

    expect(screen.getByRole('button', { name: /^Flush DNS/ })).toBeDisabled();
  });
});
