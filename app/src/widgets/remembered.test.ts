// Tools come back as they were left: each is opened, used, closed and
// opened again.
import { cleanup, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { FakeServiceClient } from '../lib/service/fake-client';
import { renderWidgetWindow } from '../test/render-widget';
import { askToShow } from './dhcp/dhcp';
import { tools } from './registry';

type ToolId = keyof typeof tools;

function open(tool: ToolId) {
  renderWidgetWindow(tools[tool], 'large', {
    service: new FakeServiceClient({ state: 'connected', version: '1.0.0' }),
  });
}

function reopen(tool: ToolId) {
  cleanup();
  open(tool);
}

describe('A tool opened again', () => {
  it.each([
    ['ping', 'Traceroute'],
    ['ports', 'Listening'],
    ['routing', 'Firewall rules'],
    ['dhcp', 'Leases'],
  ] as [ToolId, string][])('shows the tab it was left on: %s', async (tool, name) => {
    open(tool);
    const tab = () => screen.getByRole('tab', { name: new RegExp(name) });
    expect(tab()).toHaveAttribute('aria-selected', 'false');
    await userEvent.click(tab());

    reopen(tool);

    expect(tab()).toHaveAttribute('aria-selected', 'true');
  });

  it('shows the tab it was left on: speed-test', async () => {
    open('speed-test');
    const second = () => screen.getAllByRole('tab')[1];
    await userEvent.click(second());

    reopen('speed-test');

    expect(second()).toHaveAttribute('aria-selected', 'true');
  });

  it('shows the tab another widget asks for, whatever it was left on', async () => {
    open('dhcp');
    await userEvent.click(screen.getByRole('tab', { name: /Leases/ }));
    cleanup();
    askToShow('options');

    open('dhcp');

    expect(screen.getByRole('tab', { name: /Options/ })).toHaveAttribute('aria-selected', 'true');
  });

  it('has the subnet that was typed', async () => {
    open('subnet');
    const typed = () => screen.getAllByRole('textbox')[0];
    await userEvent.clear(typed());
    await userEvent.type(typed(), '10.20.0.0/16');

    reopen('subnet');

    expect(typed()).toHaveValue('10.20.0.0/16');
  });

  it('has the DNS question that was typed', async () => {
    open('dns');
    const typed = () => screen.getAllByRole('textbox')[0];
    await waitFor(() => expect(typed()).toBeEnabled());
    await userEvent.type(typed(), 'printer.lab');

    reopen('dns');

    expect(typed()).toHaveValue('printer.lab');
  });

  it('has the filters that were set', async () => {
    open('scanner');
    const openPorts = () => screen.getAllByRole('checkbox')[1];
    expect(openPorts()).not.toBeChecked();
    await userEvent.click(openPorts());

    reopen('scanner');

    expect(openPorts()).toBeChecked();
  });
});
