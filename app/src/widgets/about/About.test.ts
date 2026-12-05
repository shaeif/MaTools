import { describe, expect, it } from 'vitest';
import { screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { renderWidgetWindow } from '../../test/render-widget';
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

  it('opens the MaTools Service log', async () => {
    const user = userEvent.setup();
    const window = open();

    await user.click(screen.getByRole('button', { name: /^MaTools Service log/ }));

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
