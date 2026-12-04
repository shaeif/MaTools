import { describe, expect, it } from 'vitest';
import { screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { PING, PING_CHANGED, SET_PING, type PingSettings } from './ping';

const blocked: PingSettings = {
  allowed: false,
  profiles: { domain: true, private: true, public: false },
  ipv6: true,
};

function serviceWith(settings: PingSettings = blocked) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(PING, settings);
  service.respond(SET_PING, (params: unknown) => params);
  return service;
}

const toggle = () => screen.getByRole('button', { name: 'Allow ping' });
const profiles = () => screen.getByRole('group', { name: 'Firewall profiles for ping' });
const profile = (name: string) => within(profiles()).getByRole('button', { name });
const sets = (service: FakeServiceClient) =>
  service.recordedRequests.filter((r) => r.method === SET_PING).map((r) => r.params);

async function open(service = serviceWith()) {
  renderWidgetWindow(tools.toolbox, 'large', { service });
  await screen.findByText(/pings/);
  return service;
}

describe('Toolbox: Allow ping', () => {
  it('says when this PC does not answer pings', async () => {
    await open();

    expect(toggle()).toHaveAttribute('aria-pressed', 'false');
    expect(screen.getByText('Blocked: this PC won’t answer pings')).toBeInTheDocument();
    expect(profile('Domain')).toBeDisabled();
  });

  it('shows which Network profiles answer pings', async () => {
    await open(
      serviceWith({
        allowed: true,
        profiles: { domain: false, private: true, public: true },
        ipv6: false,
      }),
    );

    expect(toggle()).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText('Answers pings on Private, Public · IPv4')).toBeInTheDocument();
    expect(profile('Private')).toHaveAttribute('aria-pressed', 'true');
    expect(profile('Domain')).toHaveAttribute('aria-pressed', 'false');
    expect(profile('IPv6')).toHaveAttribute('aria-pressed', 'false');
  });

  it('allows ping for the chosen profiles', async () => {
    const service = await open();

    await userEvent.click(toggle());

    expect(
      await screen.findByText('Answers pings on Domain, Private · IPv4 + IPv6'),
    ).toBeInTheDocument();
    expect(sets(service)).toEqual([{ ...blocked, allowed: true }]);
  });

  it('changes the profiles while ping is allowed', async () => {
    const service = await open(serviceWith({ ...blocked, allowed: true }));

    await userEvent.click(profile('Public'));
    await userEvent.click(profile('IPv6'));

    expect(sets(service)).toEqual([
      { allowed: true, profiles: { domain: true, private: true, public: true }, ipv6: true },
      { allowed: true, profiles: { domain: true, private: true, public: true }, ipv6: false },
    ]);
  });

  it('keeps at least one profile while ping is allowed', async () => {
    await open(
      serviceWith({
        allowed: true,
        profiles: { domain: false, private: true, public: false },
        ipv6: true,
      }),
    );

    expect(profile('Private')).toBeDisabled();
    expect(profile('Domain')).toBeEnabled();
  });

  it('blocks ping', async () => {
    const service = await open(serviceWith({ ...blocked, allowed: true }));

    await userEvent.click(toggle());

    expect(await screen.findByText('Blocked: this PC won’t answer pings')).toBeInTheDocument();
    expect(sets(service)).toEqual([blocked]);
  });

  it('follows a change made in another Toolbox', async () => {
    const service = await open();

    service.emit(PING_CHANGED, { ...blocked, allowed: true });

    expect(await screen.findByText(/Answers pings on/)).toBeInTheDocument();
  });

  it('says when Windows Firewall refuses', async () => {
    const service = serviceWith();
    service.respond(SET_PING, () => {
      throw new ServiceError('firewall_failed');
    });
    await open(service);

    await userEvent.click(toggle());

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Windows Firewall did not accept the change.',
    );
    expect(toggle()).toHaveAttribute('aria-pressed', 'false');
  });
});
