// What the technician can do with a found device: open its web page, SSH
// or RDP to it, ping it, wake it, reserve its address in the DHCP Server,
// and copy its IP and MAC.

import { ServiceError, type ServiceClient } from '../../lib/service/client';
import { dhcpState, saveSettings, type DhcpState } from '../dhcp/dhcp';
import type { Adapter } from '../ip-config/adapters';
import { addTarget, pingState } from '../ping/ping';
import { DEFAULT_PORT, EVERYWHERE, broadcastOf, wake } from '../wol/wol';
import type { Device } from './scanner';

/** Web ports in the order their page is preferred. */
const WEB: { port: number; secure: boolean }[] = [
  { port: 443, secure: true },
  { port: 80, secure: false },
  { port: 8443, secure: true },
  { port: 8080, secure: false },
];

/** Where its web page is: the first open web port, else plain HTTP. */
export function webPage(device: Device): { port: number; secure: boolean } {
  return WEB.find((web) => device.open_ports.includes(web.port)) ?? { port: 80, secure: false };
}

/** `192.168.50.104 B8-27-EB-12-34-56`. */
export function copyText(device: Device): string {
  return device.mac ? `${device.address} ${device.mac}` : device.address;
}

/** The broadcast address of the PC's network that holds `address`, else
 * everywhere. */
export function broadcastFor(address: string, adapters: Adapter[]): string {
  const value = toNumber(address);
  if (value === null) return EVERYWHERE;
  for (const adapter of adapters.filter((a) => a.connected)) {
    for (const i of adapter.addresses) {
      const own = toNumber(i.address);
      const mask = i.prefix === 0 ? 0 : (0xffffffff << (32 - i.prefix)) >>> 0;
      if (own !== null && (own & mask) >>> 0 === (value & mask) >>> 0) {
        return broadcastOf(i.address, i.prefix);
      }
    }
  }
  return EVERYWHERE;
}

function toNumber(address: string): number | null {
  const parts = address.split('.');
  if (parts.length !== 4) return null;
  return parts.reduce((n, part) => n * 256 + Number(part), 0) >>> 0;
}

/** Pings the device in the Ping tool (unless it is pinged already). */
export async function pingDevice(client: ServiceClient, device: Device): Promise<void> {
  const state = await pingState(client);
  if (!state.targets.some((t) => t.address === device.address || t.target === device.address)) {
    await addTarget(client, device.address);
  }
}

/** Sends the device a magic packet on its network. */
export async function wakeDevice(
  client: ServiceClient,
  device: Device,
  adapters: Adapter[],
): Promise<void> {
  if (!device.mac) throw new ServiceError('no_mac');
  await wake(client, {
    mac: device.mac,
    address: broadcastFor(device.address, adapters),
    port: DEFAULT_PORT,
  });
}

/** Reserves the device's address for its MAC in the DHCP Server's saved
 * settings, replacing any reservation for that MAC or address. */
export async function reserveDevice(client: ServiceClient, device: Device): Promise<DhcpState> {
  if (!device.mac) throw new ServiceError('no_mac');
  if (toNumber(device.address) === null) throw new ServiceError('not_ipv4');
  const { settings } = await dhcpState(client);
  if (!settings) throw new ServiceError('dhcp_not_set_up');
  const others = settings.reservations.filter(
    (r) => r.mac !== device.mac && r.address !== device.address,
  );
  return saveSettings(client, {
    ...settings,
    reservations: [...others, { mac: device.mac, address: device.address, name: device.hostname }],
  });
}
