import { describe, expect, it } from 'vitest';
import { screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { renderWidgetWindow } from '../../test/render-widget';
import { FakeServiceClient } from '../../lib/service/fake-client';
import type { ServiceStatus } from '../../lib/service/client';
import { tools } from '../registry';
import { version } from '../../../package.json';

function open() {
  return renderWidgetWindow(tools.about, 'large').window;
}

describe('About MaTools', () => {
  it('is a widget titled About MaTools that needs no service', () => {
    open();

    expect(screen.getByRole('region', { name: 'About MaTools widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'About MaTools' })).toBeInTheDocument();
    expect(tools.about.offline).toBe(true);
  });

  it('says which version is running and who made it', () => {
    open();

    expect(
      screen.getByText(`Version ${version} · Network toolbox for Windows 11`),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Shaeif Thajudheen' })).toBeInTheDocument();
  });

  it.each<[ServiceStatus, string]>([
    [{ state: 'connected', version: '1.2.3' }, 'Connected to MaTools Service v1.2.3'],
    [
      { state: 'connected', version: '1.2.3', inApp: true },
      'Windows asks before each change that needs an administrator',
    ],
    [{ state: 'not_running' }, 'MaTools Service is not running'],
  ])('says how MaTools makes its changes: %j', async (status, words) => {
    renderWidgetWindow(tools.about, 'large', { service: new FakeServiceClient(status) });

    expect(await screen.findByText(words)).toBeInTheDocument();
  });

  it('has no service logs without the service', async () => {
    const service = new FakeServiceClient({ state: 'connected', version: '1.2.3', inApp: true });
    renderWidgetWindow(tools.about, 'large', { service });

    await screen.findByText(/^Windows asks/);
    expect(screen.queryByRole('button', { name: /^Service logs folder/ })).toBeNull();
    expect(screen.getByRole('button', { name: /^App logs folder/ })).toBeInTheDocument();
  });

  it('opens each project page in the browser', async () => {
    const user = userEvent.setup();
    const window = open();
    const links = within(screen.getByRole('list', { name: 'Project pages' }));

    for (const name of ['Website', 'Source code', 'Report a problem', 'Privacy', 'Licence']) {
      await user.click(links.getByRole('button', { name: new RegExp(`^${name}`) }));
    }
    await user.click(screen.getByRole('button', { name: 'Shaeif Thajudheen' }));

    expect(window.recordedProjectPages).toEqual([
      'website',
      'source',
      'issues',
      'privacy',
      'licence',
      'author',
    ]);
  });

  it('opens the MaTools log', async () => {
    const user = userEvent.setup();
    const window = open();

    await user.click(screen.getByRole('button', { name: /^MaTools log/ }));

    expect(window.serviceLogOpens).toBe(1);
  });

  it('opens the folders with every log and crash report', async () => {
    const user = userEvent.setup();
    const window = open();

    await user.click(screen.getByRole('button', { name: /^Service logs folder/ }));
    await user.click(screen.getByRole('button', { name: /^App logs folder/ }));

    expect(window.recordedLogFolders).toEqual(['service', 'app']);
  });

  it('credits the open-source parts it ships with', () => {
    open();

    expect(screen.getByText(/iperf3 \(BSD licence\) with Cygwin \(LGPLv3\)/)).toBeInTheDocument();
  });
});
