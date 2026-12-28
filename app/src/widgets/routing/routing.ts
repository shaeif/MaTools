// Routing: the PC's IPv4 routes and forwarding between adapters. Mirrors
// crates/protocol/src/routing.rs.

import type { ServiceClient } from '../../lib/service/client';
import { parseIpv4, parseMask } from '../ip-config/form';

export const STATE = 'routing.state';
export const ADD = 'routing.add';
export const UPDATE = 'routing.update';
export const REMOVE = 'routing.remove';
export const SET_INTERFACE = 'routing.set_interface';

export const MAX_METRIC = 9999;

export interface RouteSettings {
  destination: string;
  prefix: number;
  /** `null` for a network on the adapter's own link. */
  gateway: string | null;
  interface: number;
  /** The route's own metric; Windows adds the adapter's to it. */
  metric: number;
  persistent: boolean;
}

export interface Route extends RouteSettings {
  kind: 'manual' | 'dhcp' | 'system';
}

export interface RoutingInterface {
  interface: number;
  adapter_id: string | null;
  name: string;
  connected: boolean;
  forwarding: boolean;
  metric: number;
  automatic_metric: boolean;
}

export interface RoutingState {
  routes: Route[];
  interfaces: RoutingInterface[];
}

export const routing = (client: ServiceClient) => client.request<RoutingState>(STATE);
export const addRoute = (client: ServiceClient, route: RouteSettings) =>
  client.request<RoutingState>(ADD, route);
export const updateRoute = (client: ServiceClient, from: RouteSettings, to: RouteSettings) =>
  client.request<RoutingState>(UPDATE, { from, to });
export const removeRoute = (client: ServiceClient, route: RouteSettings) =>
  client.request<RoutingState>(REMOVE, route);
export const setInterface = (
  client: ServiceClient,
  change: { interface: number; forwarding: boolean; metric: number | null },
) => client.request<RoutingState>(SET_INTERFACE, change);

/** The route without where it came from, as requests carry it. */
export function settingsOf(route: Route): RouteSettings {
  const { destination, prefix, gateway, interface: adapter, metric, persistent } = route;
  return { destination, prefix, gateway, interface: adapter, metric, persistent };
}

export const routeKey = (r: RouteSettings) =>
  `${r.destination}/${r.prefix} ${r.gateway ?? ''} ${r.interface}`;

/** `10.0.0.0/8`, `10.0.0.0 255.0.0.0` or `default`; `null` if it is none. */
export function parseDestination(typed: string): { destination: string; prefix: number } | null {
  const words = typed.trim().toLowerCase();
  if (words === 'default') return { destination: '0.0.0.0', prefix: 0 };
  if (words === '0.0.0.0/0') return { destination: '0.0.0.0', prefix: 0 };
  const [address, mask, ...rest] = words.split(/\s*\/\s*|\s+/);
  const destination = parseIpv4(address);
  const prefix = mask === undefined ? 32 : parseMask(mask);
  if (rest.length > 0 || destination === null || prefix === null) return null;
  return { destination, prefix };
}
