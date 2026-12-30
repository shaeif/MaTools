// Every tool that has a widget, by the name used in the page address
// `#/w/<tool>/<size>`. Add a tool here to make its widget openable (see
// "Adding a widget" in the conventions).

import { text } from '../lib/text';
import About from './about/About.svelte';
import AboutIcon from './about/AboutIcon.svelte';
import Capture from './capture/Capture.svelte';
import CaptureIcon from './capture/CaptureIcon.svelte';
import DnsIcon from './dns/DnsIcon.svelte';
import DnsLookup from './dns/DnsLookup.svelte';
import ExtraIpIcon from './extra-ip/ExtraIpIcon.svelte';
import ExtraIps from './extra-ip/ExtraIps.svelte';
import IpConfig from './ip-config/IpConfig.svelte';
import IpConfigIcon from './ip-config/IpConfigIcon.svelte';
import IpConfigMedium from './ip-config/IpConfigMedium.svelte';
import IpConfigSmall from './ip-config/IpConfigSmall.svelte';
import Syslog from './syslog/Syslog.svelte';
import SyslogIcon from './syslog/SyslogIcon.svelte';
import DhcpIcon from './dhcp/DhcpIcon.svelte';
import DhcpMedium from './dhcp/DhcpMedium.svelte';
import DhcpServer from './dhcp/DhcpServer.svelte';
import DhcpSmall from './dhcp/DhcpSmall.svelte';
import Ping from './ping/Ping.svelte';
import PingIcon from './ping/PingIcon.svelte';
import PingSmall from './ping/PingSmall.svelte';
import PortCheck from './ports/PortCheck.svelte';
import PortsIcon from './ports/PortsIcon.svelte';
import QuickActions from './quick/QuickActions.svelte';
import QuickIcon from './quick/QuickIcon.svelte';
import Routing from './routing/Routing.svelte';
import RoutingIcon from './routing/RoutingIcon.svelte';
import IpScanner from './scanner/IpScanner.svelte';
import ScannerIcon from './scanner/ScannerIcon.svelte';
import SubnetCalc from './subnet/SubnetCalc.svelte';
import SubnetIcon from './subnet/SubnetIcon.svelte';
import TftpIcon from './tftp/TftpIcon.svelte';
import TftpServer from './tftp/TftpServer.svelte';
import type { Tool } from './tool';
import Traffic from './traffic/Traffic.svelte';
import TrafficIcon from './traffic/TrafficIcon.svelte';
import TrafficSmall from './traffic/TrafficSmall.svelte';
import HostsFile from './hosts/HostsFile.svelte';
import HostsIcon from './hosts/HostsIcon.svelte';
import SpeedIcon from './speed/SpeedIcon.svelte';
import SpeedTest from './speed/SpeedTest.svelte';
import InternetSharing from './sharing/InternetSharing.svelte';
import NeighborDiscovery from './neighbors/NeighborDiscovery.svelte';
import NeighborsSmall from './neighbors/NeighborsSmall.svelte';
import NeighborsIcon from './neighbors/NeighborsIcon.svelte';
import SharingIcon from './sharing/SharingIcon.svelte';
import Wifi from './wifi/Wifi.svelte';
import WifiIcon from './wifi/WifiIcon.svelte';
import WifiSmall from './wifi/WifiSmall.svelte';
import Wol from './wol/Wol.svelte';
import WolIcon from './wol/WolIcon.svelte';
import Toolbox from './toolbox/Toolbox.svelte';
import ToolboxIcon from './toolbox/ToolboxIcon.svelte';

export const tools: Record<string, Tool> = {
  toolbox: {
    id: 'toolbox',
    title: text.toolbox.title,
    label: text.toolbox.widgetLabel,
    icon: ToolboxIcon,
    approval: 'some',
    sizes: { large: { component: Toolbox, width: 376, height: 608 } },
  },
  'ip-config': {
    id: 'ip-config',
    title: text.ipConfig.title,
    label: text.ipConfig.widgetLabel,
    icon: IpConfigIcon,
    approval: 'all',
    sizes: {
      small: { component: IpConfigSmall, width: 180, height: 180 },
      medium: { component: IpConfigMedium, width: 376, height: 180 },
      large: { component: IpConfig, width: 376, height: 480 },
    },
  },
  dhcp: {
    id: 'dhcp',
    title: text.dhcp.title,
    label: text.dhcp.widgetLabel,
    icon: DhcpIcon,
    approval: 'all',
    sizes: {
      small: { component: DhcpSmall, width: 180, height: 180 },
      medium: { component: DhcpMedium, width: 376, height: 180 },
      large: { component: DhcpServer, width: 376, height: 612 },
    },
  },
  scanner: {
    id: 'scanner',
    title: text.scanner.title,
    label: text.scanner.widgetLabel,
    icon: ScannerIcon,
    sizes: { large: { component: IpScanner, width: 376, height: 612 } },
  },
  ping: {
    id: 'ping',
    title: text.ping.title,
    label: text.ping.widgetLabel,
    icon: PingIcon,
    sizes: {
      small: { component: PingSmall, width: 180, height: 180 },
      large: { component: Ping, width: 424, height: 560 },
    },
  },
  ports: {
    id: 'ports',
    title: text.ports.title,
    label: text.ports.widgetLabel,
    icon: PortsIcon,
    sizes: { large: { component: PortCheck, width: 424, height: 560 } },
  },
  tftp: {
    id: 'tftp',
    title: text.tftp.title,
    label: text.tftp.widgetLabel,
    icon: TftpIcon,
    approval: 'all',
    sizes: { large: { component: TftpServer, width: 376, height: 700 } },
  },
  'extra-ip': {
    id: 'extra-ip',
    title: text.extraIp.title,
    label: text.extraIp.widgetLabel,
    icon: ExtraIpIcon,
    approval: 'all',
    sizes: { large: { component: ExtraIps, width: 424, height: 500 } },
  },
  dns: {
    id: 'dns',
    title: text.dns.title,
    label: text.dns.widgetLabel,
    icon: DnsIcon,
    sizes: { large: { component: DnsLookup, width: 424, height: 540 } },
  },
  traffic: {
    id: 'traffic',
    title: text.traffic.title,
    label: text.traffic.widgetLabel,
    icon: TrafficIcon,
    sizes: {
      small: { component: TrafficSmall, width: 180, height: 180 },
      large: { component: Traffic, width: 424, height: 500 },
    },
  },
  wifi: {
    id: 'wifi',
    title: text.wifi.title,
    label: text.wifi.widgetLabel,
    icon: WifiIcon,
    approval: 'some',
    sizes: {
      small: { component: WifiSmall, width: 180, height: 180 },
      large: { component: Wifi, width: 424, height: 560 },
    },
  },
  hosts: {
    id: 'hosts',
    title: text.hosts.title,
    label: text.hosts.widgetLabel,
    icon: HostsIcon,
    approval: 'all',
    sizes: { large: { component: HostsFile, width: 424, height: 540 } },
  },
  'speed-test': {
    id: 'speed-test',
    title: text.speed.title,
    label: text.speed.widgetLabel,
    icon: SpeedIcon,
    approval: 'some',
    sizes: { large: { component: SpeedTest, width: 424, height: 560 } },
  },
  sharing: {
    id: 'sharing',
    title: text.sharing.title,
    label: text.sharing.widgetLabel,
    icon: SharingIcon,
    approval: 'all',
    sizes: { large: { component: InternetSharing, width: 424, height: 500 } },
  },
  routing: {
    id: 'routing',
    title: text.routing.title,
    label: text.routing.widgetLabel,
    icon: RoutingIcon,
    approval: 'all',
    sizes: { large: { component: Routing, width: 680, height: 600 } },
  },
  neighbors: {
    id: 'neighbors',
    approval: 'all',
    title: text.neighbors.title,
    label: text.neighbors.widgetLabel,
    icon: NeighborsIcon,
    sizes: {
      small: { component: NeighborsSmall, width: 180, height: 180 },
      large: { component: NeighborDiscovery, width: 424, height: 700 },
    },
  },
  capture: {
    id: 'capture',
    title: text.capture.title,
    label: text.capture.widgetLabel,
    icon: CaptureIcon,
    approval: 'all',
    sizes: { large: { component: Capture, width: 860, height: 660 } },
  },
  subnet: {
    id: 'subnet',
    title: text.subnet.title,
    label: text.subnet.widgetLabel,
    icon: SubnetIcon,
    offline: true,
    sizes: { large: { component: SubnetCalc, width: 424, height: 580 } },
  },
  quick: {
    id: 'quick',
    title: text.quick.title,
    label: text.quick.widgetLabel,
    icon: QuickIcon,
    approval: 'all',
    sizes: { large: { component: QuickActions, width: 424, height: 620 } },
  },
  wol: {
    id: 'wol',
    title: text.wol.title,
    label: text.wol.widgetLabel,
    icon: WolIcon,
    sizes: { large: { component: Wol, width: 424, height: 500 } },
  },
  about: {
    id: 'about',
    title: text.about.title,
    label: text.about.widgetLabel,
    icon: AboutIcon,
    offline: true,
    sizes: { large: { component: About, width: 376, height: 590 } },
  },
  syslog: {
    id: 'syslog',
    title: text.syslog.title,
    label: text.syslog.widgetLabel,
    icon: SyslogIcon,
    approval: 'all',
    sizes: { large: { component: Syslog, width: 376, height: 612 } },
  },
};
