import { afterEach, describe, expect, it } from 'vitest';
import { fireEvent, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { takeShowRequest } from '../dhcp/dhcp';
import { tools } from '../registry';
import {
  CHANGED,
  SAVE_SETTINGS,
  START,
  STATE,
  STOP,
  TRANSFER,
  type TftpSettings,
  type TftpState,
  type Transfer,
} from './tftp';

const lab: Adapter = {
  id: '{L}',
  name: 'Lab',
  description: 'USB 2.5GbE',
  connected: true,
  speed_bps: 2_500_000_000,
  mac: null,
  dhcp: false,
  addresses: [{ address: '10.0.50.1', prefix: 24 }],
  gateway: null,
  dns: [],
  dns_automatic: false,
};

const saved: TftpSettings = {
  adapter_id: '{L}',
  root: 'D:\\Firmware',
  allow_uploads: false,
  allow_overwrite: false,
  protocol: 'tftp',
  user_name: '',
  password: '',
};

const fresh: TftpState = {
  running: false,
  settings: null,
  address: null,
  host_key: null,
  transfers: [],
};
const stopped: TftpState = { ...fresh, settings: saved };
const running: TftpState = { ...stopped, running: true, address: '10.0.50.1' };

function transfer(partial: Partial<Transfer> = {}): Transfer {
  return {
    id: 1,
    client: '10.0.50.20',
    file: 'firmware/c9300.bin',
    direction: 'download',
    size: 4 * 1024 * 1024,
    transferred: 1024 * 1024,
    status: 'active',
    error: null,
    started_at: 0,
    ...partial,
  };
}

function serviceWith(state: TftpState) {
  const service = new FakeServiceClient({
    state: 'connected',
    version: '1.0.0',
  });
  service.respond(ADAPTERS, { adapters: [lab] });
  service.respond(STATE, state);
  service.respond(SAVE_SETTINGS, (settings: TftpSettings) => ({
    ...state,
    settings,
  }));
  return service;
}

function open(service: FakeServiceClient, window?: FakeWidgetWindow) {
  return renderWidgetWindow(tools.tftp, 'large', { service, window });
}

const serverSwitch = () => screen.getByRole('button', { name: 'File Server' });
const root = () => screen.getByRole('textbox', { name: 'Root folder' }) as HTMLInputElement;
const rows = () =>
  [...screen.getByRole('list', { name: 'Transfers' }).querySelectorAll('li')].map((li) =>
    li.textContent?.replace(/\s+/g, ' ').trim(),
  );

afterEach(() => localStorage.clear());

describe('File Server', () => {
  it('is a widget titled File Server', () => {
    open(serviceWith(fresh));

    expect(screen.getByRole('region', { name: 'File Server widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'File Server' })).toBeInTheDocument();
  });

  it('suggests C:\\TFTP and saves it before the first start', async () => {
    const service = serviceWith(fresh);
    service.respond(START, {
      ...running,
      settings: { ...saved, root: 'C:\\TFTP' },
    });
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());
    expect(root().value).toBe('C:\\TFTP');
    expect(screen.getByRole('checkbox', { name: 'Allow uploads' })).not.toBeChecked();

    await userEvent.click(serverSwitch());

    const methods = service.recordedRequests.map((r) => r.method);
    expect(methods.indexOf(START)).toBeGreaterThan(methods.indexOf(SAVE_SETTINGS));
    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: {
        adapter_id: '{L}',
        root: 'C:\\TFTP',
        allow_uploads: false,
        allow_overwrite: false,
        protocol: 'tftp',
        user_name: '',
        password: '',
      },
    });
    expect(await screen.findByText('TFTP on 10.0.50.1 · UDP 69')).toBeInTheDocument();
  });

  it('stops the server', async () => {
    const service = serviceWith(running);
    service.respond(STOP, stopped);
    open(service);
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true'));

    await userEvent.click(serverSwitch());

    expect(service.recordedRequests).toContainEqual({ method: STOP });
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'false'));
  });

  it('saves the root folder when typed or browsed', async () => {
    const window = new FakeWidgetWindow();
    window.setPickedFolder('E:\\Images');
    const service = serviceWith(stopped);
    open(service, window);
    await waitFor(() => expect(root().value).toBe('D:\\Firmware'));

    await userEvent.clear(root());
    await userEvent.type(root(), 'D:\\Boot{Enter}');
    await userEvent.click(screen.getByRole('button', { name: 'Browse…' }));

    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: { ...saved, root: 'D:\\Boot' },
    });
    expect(window.recordedFolderPicks).toEqual(['D:\\Boot']);
    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: { ...saved, root: 'E:\\Images' },
    });
  });

  it('never starts with another folder or sign-in than it shows', async () => {
    const service = serviceWith({ ...stopped, settings: { ...saved, protocol: 'http' } });
    service.respond(START, running);
    open(service);
    await waitFor(() => expect(root().value).toBe('D:\\Firmware'));

    // Changed and started without leaving the fields, as a screen reader can.
    await fireEvent.input(root(), { target: { value: 'D:\\Boot' } });
    await fireEvent.input(screen.getByRole('textbox', { name: 'User name' }), {
      target: { value: 'lab' },
    });
    await fireEvent.click(serverSwitch());

    await waitFor(() => expect(service.recordedRequests.at(-1)).toEqual({ method: START }));
    expect(service.recordedRequests.at(-2)).toEqual({
      method: SAVE_SETTINGS,
      params: { ...saved, protocol: 'http', root: 'D:\\Boot', user_name: 'lab' },
    });
  });

  it('allows uploads, and only then replacing files', async () => {
    const service = serviceWith(stopped);
    open(service);
    const overwrite = () =>
      screen.getByRole('checkbox', {
        name: 'Allow replacing and deleting files',
      });
    await waitFor(() =>
      expect(screen.getByRole('checkbox', { name: 'Allow uploads' })).toBeEnabled(),
    );
    expect(overwrite()).toBeDisabled();

    await userEvent.click(screen.getByRole('checkbox', { name: 'Allow uploads' }));

    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: { ...saved, allow_uploads: true },
    });
    await waitFor(() => expect(overwrite()).toBeEnabled());
  });

  it('shows transfers live with direction, size and progress', async () => {
    const service = serviceWith(running);
    open(service);
    expect(await screen.findByText('No transfers yet.')).toBeInTheDocument();

    service.emit(TRANSFER, transfer());
    await waitFor(() =>
      expect(rows()).toEqual(['firmware/c9300.bin to 10.0.50.20 · 1.0 MB of 4.0 MB']),
    );
    expect(screen.getByRole('progressbar', { name: 'firmware/c9300.bin' })).toHaveAttribute(
      'aria-valuenow',
      String(1024 * 1024),
    );
    expect(
      within(screen.getByRole('list', { name: 'Transfers' })).getByLabelText('Download'),
    ).toBeInTheDocument();

    service.emit(TRANSFER, transfer({ transferred: 4 * 1024 * 1024, status: 'done' }));
    service.emit(
      TRANSFER,
      transfer({
        id: 2,
        file: 'switch1.cfg',
        direction: 'upload',
        size: null,
        transferred: 0,
        status: 'failed',
        error: 'Uploads are turned off',
      }),
    );

    await waitFor(() =>
      expect(rows()).toEqual([
        'switch1.cfg from 10.0.50.20 · Failed: Uploads are turned off',
        'firmware/c9300.bin to 10.0.50.20 · Done · 4.0 MB',
      ]),
    );
    expect(screen.queryByRole('progressbar')).not.toBeInTheDocument();
  });

  it('follows the server starting elsewhere', async () => {
    const service = serviceWith(stopped);
    open(service);
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'false'));

    service.emit(CHANGED, running);

    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true'));
  });

  it('explains why it could not start', async () => {
    const service = serviceWith(stopped);
    service.respond(START, () => {
      throw new ServiceError('root_not_found');
    });
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());

    expect(
      await screen.findByText('The root folder doesn’t exist. Create it or choose another.'),
    ).toBeInTheDocument();
  });

  it('says when the root folder is one the user may not open or a system folder', async () => {
    const service = serviceWith(stopped);
    service.respond(START, () => {
      throw new ServiceError('root_denied');
    });
    service.respond(SAVE_SETTINGS, () => {
      throw new ServiceError('system_folder');
    });
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());
    expect(
      await screen.findByText(
        'You don’t have permission to open the root folder. Choose one you can open.',
      ),
    ).toBeInTheDocument();

    await userEvent.clear(root());
    await userEvent.type(root(), 'C:\\Windows{Enter}');
    expect(
      await screen.findByText(
        'Choose a root folder outside Windows, Program Files and ProgramData.',
      ),
    ).toBeInTheDocument();
  });

  it('opens the DHCP Server on its Options tab for network boot', async () => {
    const window = new FakeWidgetWindow();
    open(serviceWith(stopped), window);

    await userEvent.click(
      screen.getByRole('button', {
        name: 'Network boot: set DHCP options 66 and 67',
      }),
    );

    expect(window.recordedOpens).toEqual([{ tool: 'dhcp', size: 'large' }]);
    expect(takeShowRequest()).toBe('options');
  });

  it('offers TFTP, FTP, SFTP and HTTP and saves the choice', async () => {
    const service = serviceWith(stopped);
    open(service);
    const choice = (name: string) => screen.getByRole('radio', { name });
    await waitFor(() => expect(choice('FTP')).toBeEnabled());
    expect(choice('TFTP')).toBeChecked();
    expect(screen.queryByRole('textbox', { name: 'User name' })).not.toBeInTheDocument();

    await userEvent.click(choice('FTP'));

    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: { ...saved, protocol: 'ftp' },
    });
    await waitFor(() => expect(choice('FTP')).toBeChecked());
    expect(screen.getByRole('textbox', { name: 'User name' })).toBeInTheDocument();
    expect(
      screen.queryByRole('button', {
        name: 'Network boot: set DHCP options 66 and 67',
      }),
    ).not.toBeInTheDocument();
  });

  it('saves the FTP and SFTP sign-in, blank letting anyone in', async () => {
    const service = serviceWith({
      ...stopped,
      settings: { ...saved, protocol: 'sftp' },
    });
    open(service);
    const user = () => screen.getByRole('textbox', { name: 'User name' });
    await waitFor(() => expect(user()).toBeEnabled());
    expect(
      screen.getByText('Blank: anyone can sign in, with any name and password.'),
    ).toBeInTheDocument();

    await userEvent.type(user(), 'tech');
    await userEvent.type(screen.getByLabelText('Password'), 's3cret{Enter}');

    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: {
        ...saved,
        protocol: 'sftp',
        user_name: 'tech',
        password: 's3cret',
      },
    });
  });

  it('shows where FTP is served and the SFTP key clients will see', async () => {
    const service = serviceWith({
      ...running,
      settings: { ...saved, protocol: 'sftp' },
      host_key: 'SHA256:abc123',
    });
    open(service);

    expect(await screen.findByText('SFTP on 10.0.50.1 · TCP 22')).toBeInTheDocument();
    expect(screen.getByText('Key SHA256:abc123')).toBeInTheDocument();
  });

  it('serves HTTP with the same sign-in and shows the address to open', async () => {
    const service = serviceWith({
      ...running,
      settings: { ...saved, protocol: 'http' },
    });
    open(service);

    expect(await screen.findByText('HTTP on 10.0.50.1 · TCP 80')).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: 'HTTP' })).toBeChecked();
    expect(screen.getByText('http://10.0.50.1/')).toBeInTheDocument();
    expect(screen.getByRole('textbox', { name: 'User name' })).toBeInTheDocument();
  });

  it('names the port another program holds', async () => {
    const service = serviceWith({
      ...stopped,
      settings: { ...saved, protocol: 'ftp' },
    });
    service.respond(START, () => {
      throw new ServiceError('port_in_use');
    });
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());

    expect(
      await screen.findByText('Another program is using TCP 21 (another FTP server?).'),
    ).toBeInTheDocument();
  });

  it('opens the root folder', async () => {
    const window = new FakeWidgetWindow();
    open(serviceWith(stopped), window);
    await waitFor(() => expect(root().value).toBe('D:\\Firmware'));

    await userEvent.click(screen.getByRole('button', { name: 'Open folder' }));

    expect(window.recordedOpenedFolders).toEqual(['D:\\Firmware']);
  });
});
