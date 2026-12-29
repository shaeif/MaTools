import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import {
  ADD,
  parseDestination,
  REMOVE,
  SET_INTERFACE,
  STATE,
  UPDATE,
  type Route,
  type RoutingState,
} from './routing';
import {
  ADD_RULE,
  ENABLE_RULE,
  REMOVE_IDLE,
  REMOVE_RULE,
  RULES,
  UPDATE_RULE,
  newRule,
  type Rule,
} from './rules';

const office: Route = {
  destination: '172.16.0.0',
  prefix: 12,
  gateway: '10.0.50.254',
  interface: 7,
  metric: 5,
  persistent: true,
  kind: 'manual',
};
const state: RoutingState = {
  routes: [
    {
      ...office,
      destination: '0.0.0.0',
      prefix: 0,
      gateway: '192.168.1.1',
      interface: 16,
      metric: 0,
      persistent: false,
      kind: 'dhcp',
    },
    {
      ...office,
      destination: '10.0.50.0',
      prefix: 24,
      gateway: null,
      metric: 256,
      persistent: false,
      kind: 'system',
    },
    office,
  ],
  interfaces: [
    {
      interface: 16,
      adapter_id: '{WIFI}',
      name: 'Wi-Fi',
      connected: true,
      forwarding: false,
      metric: 30,
      automatic_metric: true,
    },
    {
      interface: 7,
      adapter_id: '{LAB}',
      name: 'Lab',
      connected: true,
      forwarding: false,
      metric: 20,
      automatic_metric: false,
    },
  ],
};
const web: Rule = {
  ...newRule(),
  name: 'Web test',
  local_ports: '8080',
  remote_ports: '*',
  local_addresses: '*',
  remote_addresses: '*',
};
const own: Rule = {
  ...newRule(),
  name: 'Core Networking',
  group: '@FirewallAPI.dll,-25000',
  protocol: 256,
};

function open() {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, state);
  service.respond(RULES, { rules: [own, web] });
  renderWidgetWindow(tools.routing, 'large', { service });
  return service;
}
const sent = (service: FakeServiceClient, method: string) =>
  service.recordedRequests.filter((r) => r.method === method).map((r) => r.params);
const { kind: _, ...officeSettings } = office;

describe('Routing', () => {
  it('shows the current routes; only those a person may change have buttons', async () => {
    open();

    const table = await screen.findByRole('table', { name: 'Routes' });
    const rows = within(table).getAllByRole('row').slice(1);
    expect(
      rows.map((row) =>
        within(row)
          .getAllByRole('cell')
          .slice(0, 5)
          .map((c) => c.textContent?.trim()),
      ),
    ).toEqual([
      ['Default', '192.168.1.1', 'Wi-Fi', '30', 'From DHCP'],
      ['10.0.50.0/24', 'On-link', 'Lab', '276', 'Windows'],
      ['172.16.0.0/12', '10.0.50.254', 'Lab', '25', 'Added'],
    ]);
    expect(within(rows[1]).queryByRole('button')).toBeNull();
  });

  it('shows one adapter’s own table', async () => {
    open();

    await userEvent.selectOptions(
      await screen.findByRole('combobox', { name: 'Route table of' }),
      'Wi-Fi',
    );

    expect(screen.queryByText('172.16.0.0/12')).toBeNull();
    expect(screen.getByRole('button', { name: 'Edit Default' })).toBeInTheDocument();
  });

  it('adds a route', async () => {
    const service = open();
    service.respond(ADD, state);

    await userEvent.click(await screen.findByRole('button', { name: 'Add route' }));
    const form = within(screen.getByRole('form', { name: 'Add route' }));
    expect(form.getByRole('button', { name: 'Save' })).toBeDisabled();
    await userEvent.type(
      form.getByRole('textbox', { name: 'Destination' }),
      '192.168.60.0 255.255.255.0',
    );
    await userEvent.type(form.getByRole('textbox', { name: 'Gateway' }), '10.0.50.254');
    await userEvent.selectOptions(form.getByRole('combobox', { name: 'Adapter' }), 'Lab');
    await userEvent.click(form.getByRole('button', { name: 'Save' }));

    expect(sent(service, ADD)).toEqual([
      {
        destination: '192.168.60.0',
        prefix: 24,
        gateway: '10.0.50.254',
        interface: 7,
        metric: 1,
        persistent: true,
      },
    ]);
    await waitFor(() => expect(screen.queryByRole('form')).toBeNull());
  });

  it('edits a route, and keeps the form open when Windows refuses', async () => {
    const service = open();
    service.respond(UPDATE, () => {
      throw new ServiceError('permission_declined');
    });

    await userEvent.click(await screen.findByRole('button', { name: 'Edit 172.16.0.0/12' }));
    const metric = screen.getByRole('textbox', { name: 'Metric' });
    await userEvent.clear(metric);
    await userEvent.type(metric, '9');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(sent(service, UPDATE)).toEqual([
      { from: officeSettings, to: { ...officeSettings, metric: 9 } },
    ]);
    expect(await screen.findByRole('alert')).toHaveTextContent('Windows asked for permission');
    expect(screen.getByRole('form', { name: 'Edit route' })).toBeInTheDocument();
  });

  it('asks before deleting, and warns about the default route', async () => {
    const service = open();
    service.respond(REMOVE, state);

    await userEvent.click(await screen.findByRole('button', { name: 'Delete Default' }));
    expect(screen.getByText(/may lose its internet connection/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(sent(service, REMOVE)).toEqual([]);

    await userEvent.click(screen.getByRole('button', { name: 'Delete 172.16.0.0/12' }));
    await userEvent.click(screen.getByRole('button', { name: 'Yes, delete' }));
    expect(sent(service, REMOVE)).toEqual([officeSettings]);
  });

  it('turns forwarding on without changing the metric, and sets a metric', async () => {
    const service = open();
    service.respond(SET_INTERFACE, state);
    await screen.findByRole('table', { name: 'Routes' });

    await userEvent.click(screen.getByRole('tab', { name: 'Forwarding' }));
    await userEvent.click(screen.getByRole('switch', { name: 'Forwarding on Lab' }));
    await userEvent.click(screen.getByRole('button', { name: 'Change the metric of Wi-Fi' }));
    await userEvent.type(screen.getByRole('textbox', { name: 'Metric of Wi-Fi' }), '15');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(sent(service, SET_INTERFACE)).toEqual([
      { interface: 7, forwarding: true, metric: 20 },
      { interface: 16, forwarding: false, metric: 15 },
    ]);
  });

  it('finds, switches, edits and deletes firewall rules', async () => {
    const service = open();
    for (const method of [ENABLE_RULE, UPDATE_RULE, REMOVE_RULE, ADD_RULE]) {
      service.respond(method, { rules: [own, web] });
    }
    await userEvent.click(screen.getByRole('tab', { name: 'Firewall rules' }));
    expect(await screen.findByRole('switch', { name: 'Core Networking' })).toBeChecked();
    expect(screen.queryByRole('button', { name: 'Delete Core Networking' })).toBeNull();

    await userEvent.type(screen.getByRole('searchbox', { name: 'Find a rule' }), '8080');
    expect(screen.queryByRole('switch', { name: 'Core Networking' })).toBeNull();
    await userEvent.click(screen.getByRole('switch', { name: 'Web test' }));
    expect(sent(service, ENABLE_RULE)).toEqual([{ rule: web, enabled: false }]);

    await userEvent.click(await screen.findByRole('button', { name: 'Edit Web test' }));
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Action' }), 'Block');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(sent(service, UPDATE_RULE)).toEqual([{ from: web, to: { ...web, allow: false } }]);

    await userEvent.click(await screen.findByRole('button', { name: 'Delete Web test' }));
    await userEvent.click(screen.getByRole('button', { name: 'Yes, delete' }));
    expect(sent(service, REMOVE_RULE)).toEqual([web]);
  });

  it('adds a firewall rule', async () => {
    const service = open();
    service.respond(ADD_RULE, { rules: [own, web] });
    await userEvent.click(screen.getByRole('tab', { name: 'Firewall rules' }));
    const add = await screen.findByRole('button', { name: 'Add rule' });
    await waitFor(() => expect(add).toBeEnabled());
    await userEvent.click(add);
    await userEvent.type(screen.getByRole('textbox', { name: 'Name' }), 'SSH');
    await userEvent.type(screen.getByRole('textbox', { name: 'Ports on this PC' }), '22');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(sent(service, ADD_RULE)).toEqual([{ ...newRule(), name: 'SSH', local_ports: '22' }]);
  });

  it('removes the rules of stopped servers in one go', async () => {
    const service = open();
    service.respond(RULES, { rules: [web], idle: ['MaTools – Syslog', 'MaTools – iperf3'] });
    service.respond(REMOVE_IDLE, { rules: [web], idle: [] });
    await userEvent.click(screen.getByRole('tab', { name: 'Firewall rules' }));

    expect(await screen.findByText(/Syslog, iperf3/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Remove them' }));

    expect(sent(service, REMOVE_IDLE)).toHaveLength(1);
    await waitFor(() => expect(screen.queryByText(/Syslog, iperf3/)).not.toBeInTheDocument());
  });

  it('says nothing about stopped servers when they left no rules', async () => {
    open();
    await userEvent.click(screen.getByRole('tab', { name: 'Firewall rules' }));
    await screen.findByRole('switch', { name: 'Web test' });

    expect(screen.queryByRole('button', { name: 'Remove them' })).toBeNull();
  });

  it('reads destinations the ways people write them', () => {
    expect(parseDestination('default')).toEqual({ destination: '0.0.0.0', prefix: 0 });
    expect(parseDestination('10.0.0.0/8')).toEqual({ destination: '10.0.0.0', prefix: 8 });
    expect(parseDestination('10.1.2.3')).toEqual({ destination: '10.1.2.3', prefix: 32 });
    expect(parseDestination('10.0.0.0/8 x')).toBeNull();
    expect(parseDestination('ten')).toBeNull();
  });
});
