// The Toolbox's tiles: every tool of the first release, in the order of the
// design (design/tools/generate_widgets.py, "Toolbox launcher"). A tile opens
// the tool's widget once the tool is in ../registry.ts.

import type { ServerName } from '../../lib/service/client';
import { text } from '../../lib/text';

export interface Tile {
  /** Tool id, as in the page address `#/w/<id>/<size>`. */
  id: keyof typeof text.tools;
  /** Inner SVG markup of the 24×24 icon, from the design's ICONS. */
  icon: string;
  /** The server this tool runs in the MaTools Service, if any. */
  server?: ServerName;
  /** Works only with the MaTools Service, so not in the Store version (ADR 0007). */
  needsService?: boolean;
}

export const tiles: Tile[] = [
  {
    id: 'ip-config',
    icon: '<rect x="9" y="3" width="6" height="5" rx="1"></rect><rect x="3" y="16" width="6" height="5" rx="1"></rect><rect x="15" y="16" width="6" height="5" rx="1"></rect><path d="M12 8v4M6 16v-4h12v4"></path>',
  },
  {
    id: 'dhcp',
    server: 'dhcp',
    icon: '<rect x="3" y="4" width="18" height="7" rx="1.5"></rect><rect x="3" y="13" width="18" height="7" rx="1.5"></rect><path d="M7 7.5h.01M7 16.5h.01"></path>',
  },
  {
    id: 'scanner',
    icon: '<circle cx="11" cy="11" r="7"></circle><path d="M21 21l-4.3-4.3"></path><path d="M11 8v3l2 2"></path>',
  },
  { id: 'ping', icon: '<path d="M3 12h4l3-8 4 16 3-8h4"></path>' },
  {
    id: 'ports',
    icon: '<path d="M9 7V3M15 7V3"></path><rect x="6" y="7" width="12" height="6" rx="1"></rect><path d="M12 13v4a3 3 0 0 1-3 3"></path>',
  },
  {
    id: 'tftp',
    server: 'tftp',
    icon: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"></path><path d="M9 13h6M13 11l2 2-2 2"></path>',
  },
  {
    id: 'syslog',
    server: 'syslog',
    icon: '<path d="M8 6h13M8 12h13M8 18h13"></path><path d="M3 6h.01M3 12h.01M3 18h.01"></path>',
  },
  { id: 'quick', icon: '<path d="M13 2L4 14h7l-1 8 9-12h-7z"></path>' },
  { id: 'wol', icon: '<path d="M12 3v9"></path><path d="M6.3 6.3a8 8 0 1 0 11.4 0"></path>' },
  { id: 'extra-ip', icon: '<path d="M12 3l9 5-9 5-9-5z"></path><path d="M3 13l9 5 9-5"></path>' },
  {
    id: 'subnet',
    icon: '<rect x="5" y="3" width="14" height="18" rx="2"></rect><path d="M8 7h8M8 11h.01M12 11h.01M16 11h.01M8 15h.01M12 15h.01M16 15h.01"></path>',
  },
  {
    id: 'dns',
    icon: '<circle cx="12" cy="12" r="9"></circle><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"></path>',
  },
  { id: 'traffic', icon: '<path d="M4 20V10M10 20V4M16 20v-7M2 20h20"></path>' },
  {
    id: 'wifi',
    icon: '<path d="M2 9a15 15 0 0 1 20 0"></path><path d="M5 12.5a10 10 0 0 1 14 0"></path><path d="M8.5 16a5 5 0 0 1 7 0"></path><path d="M12 19.5h.01"></path>',
  },
  {
    id: 'hosts',
    icon: '<path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"></path><path d="M14 3v6h6M8 13h8M8 17h5"></path>',
  },
  { id: 'speed-test', icon: '<path d="M4 18a9 9 0 1 1 16 0"></path><path d="M12 14l4-5"></path>' },
  {
    id: 'sharing',
    needsService: true,
    icon: '<circle cx="6" cy="12" r="2.5"></circle><circle cx="18" cy="6" r="2.5"></circle><circle cx="18" cy="18" r="2.5"></circle><path d="M8.2 10.8l7.6-3.6M8.2 13.2l7.6 3.6"></path>',
  },
  {
    id: 'neighbors',
    server: 'neighbors',
    icon: '<rect x="2" y="9" width="7" height="6" rx="1"></rect><rect x="15" y="9" width="7" height="6" rx="1"></rect><path d="M9 12h6"></path><path d="M5.5 9V5h13v4"></path>',
  },
  {
    id: 'routing',
    icon: '<path d="M3 12h6l6-7h6M9 12l6 7h6"></path><path d="M18 2l3 3-3 3M18 16l3 3-3 3"></path>',
  },
  {
    id: 'capture',
    server: 'capture',
    icon: '<path d="M4 5h16l-6 7v6l-4 2v-8z"></path>',
  },
];
