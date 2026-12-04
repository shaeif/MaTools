import { describe, expect, it } from 'vitest';
import { fireEvent, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';

function open() {
  // The calculator works without the service.
  return renderWidgetWindow(tools.subnet, 'large', {
    service: new FakeServiceClient({ state: 'not_running' }),
  });
}

const facts = () =>
  Object.fromEntries(
    [...screen.getAllByRole('definition')[0].closest('dl')!.querySelectorAll('div')].map((row) => [
      row.querySelector('dt')!.textContent,
      row.querySelector('dd')!.textContent,
    ]),
  );

const subnets = () =>
  [...screen.getByRole('list', { name: 'Smaller subnets' }).querySelectorAll('li')].map((li) =>
    [...li.querySelectorAll('span')].map((span) => span.textContent).join(' '),
  );

async function type(value: string) {
  const input = screen.getByRole('textbox', { name: 'Address / prefix or mask' });
  await userEvent.clear(input);
  await userEvent.type(input, value);
}

describe('Subnet Calculator', () => {
  it('is a widget titled Subnet Calculator', () => {
    open();

    expect(screen.getByRole('region', { name: 'Subnet Calculator widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Subnet Calculator' })).toBeInTheDocument();
  });

  it('works without the service, so it shows no notice about it', () => {
    open();

    expect(screen.queryByText('MaTools Service is not running')).toBeNull();
    expect(screen.getByRole('textbox', { name: 'Address / prefix or mask' })).toBeEnabled();
  });

  it('starts on the design’s example, 192.168.50.10/24, split into /26s', () => {
    open();

    expect(facts()).toEqual({
      Network: '192.168.50.0/24',
      Broadcast: '192.168.50.255',
      'First host': '192.168.50.1',
      'Last host': '192.168.50.254',
      'Usable hosts': '254',
      'Subnet mask': '255.255.255.0',
      Wildcard: '0.0.0.255',
      Type: 'Class C · private',
    });
    expect(screen.getByText('Mask 11111111.11111111.11111111.00000000')).toBeInTheDocument();
    expect(subnets()).toEqual([
      '192.168.50.0/26 192.168.50.1 – 62',
      '192.168.50.64/26 192.168.50.65 – 126',
      '192.168.50.128/26 192.168.50.129 – 190',
      '192.168.50.192/26 192.168.50.193 – 254',
    ]);
    expect(screen.getByText('4 subnets of 62 hosts')).toBeInTheDocument();
  });

  it('works out an address typed with a mask', async () => {
    open();

    await type('10.0.0.1 255.255.0.0');

    expect(facts()).toMatchObject({
      Network: '10.0.0.0/16',
      'Usable hosts': '65,534',
      Wildcard: '0.0.255.255',
      Type: 'Class A · private',
    });
    expect(screen.getByRole('slider', { name: 'Prefix' })).toHaveValue('16');
  });

  it('shows an inline message for what it cannot read', async () => {
    open();

    await type('192.168.50/24');

    expect(screen.getByRole('alert')).toHaveTextContent(
      'Type an address like 192.168.50.10/24 or 10.0.0.1 255.255.0.0',
    );
    expect(screen.queryByRole('list', { name: 'Smaller subnets' })).toBeNull();
  });

  it('changes the prefix with the slider', async () => {
    open();

    await fireEvent.input(screen.getByRole('slider', { name: 'Prefix' }), {
      target: { value: '20' },
    });

    expect(screen.getByRole('textbox', { name: 'Address / prefix or mask' })).toHaveValue(
      '192.168.50.10/20',
    );
    expect(facts()).toMatchObject({ Network: '192.168.48.0/20', 'Usable hosts': '4,094' });
  });

  it('lists the first subnets of a split and how many there are', async () => {
    open();
    await type('10.0.0.0/16');

    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Split prefix' }), '/24');

    expect(subnets()).toEqual([
      '10.0.0.0/24 10.0.0.1 – 254',
      '10.0.1.0/24 10.0.1.1 – 254',
      '10.0.2.0/24 10.0.2.1 – 254',
      '10.0.3.0/24 10.0.3.1 – 254',
    ]);
    expect(screen.getByText('and 252 more · 256 subnets of 254 hosts')).toBeInTheDocument();
  });
});
