// The Subnet Calculator's arithmetic: an IPv4 address with a prefix or a
// mask, what its subnet holds, and how it splits into smaller ones. Works
// as the design's calculator (design/tools/generate_widgets.py, part 9).

export interface Typed {
  /** The address as a 32-bit number. */
  ip: number;
  prefix: number;
}

export interface Details {
  /** `192.168.50.0/24`. */
  network: string;
  broadcast: string;
  firstHost: string;
  lastHost: string;
  usableHosts: number;
  mask: string;
  wildcard: string;
  /** `A` to `E`. */
  addressClass: string;
  private: boolean;
  /** `11111111.11111111.11111111.00000000`. */
  maskBinary: string;
}

export interface Split {
  prefix: number;
  /** The first few subnets: `192.168.50.0/26` and `192.168.50.1 – 62`. */
  first: { network: string; range: string }[];
  /** How many subnets there are in all. */
  count: number;
  /** Usable hosts in each. */
  hostsEach: number;
}

/** The default when only an address is typed. */
export const DEFAULT_PREFIX = 24;
/** How many of the split subnets are listed. */
export const SHOWN_SUBNETS = 4;
/** How much smaller a split can go: up to 8 bits more. */
export const SPLIT_DEPTH = 8;

/** `192.168.50.10/24`, `192.168.50.10 / 24`, `10.0.0.1 255.255.0.0` or a bare address. */
export function parseTyped(text: string): Typed | null {
  const m = text
    .trim()
    .match(/^(\d{1,3}(?:\.\d{1,3}){3})\s*(?:\/\s*(\d{1,2})|\s+(\d{1,3}(?:\.\d{1,3}){3}))?$/);
  if (!m) return null;
  const ip = toNumber(m[1]);
  if (ip === null) return null;
  let prefix = DEFAULT_PREFIX;
  if (m[2]) prefix = Number(m[2]);
  else if (m[3]) {
    const mask = toNumber(m[3]);
    if (mask === null) return null;
    const bits = mask.toString(2).padStart(32, '0');
    if (!/^1+0*$/.test(bits)) return null;
    prefix = bits.indexOf('0') === -1 ? 32 : bits.indexOf('0');
  }
  if (prefix < 1 || prefix > 32) return null;
  return { ip, prefix };
}

export function details({ ip, prefix }: Typed): Details {
  const mask = maskOf(prefix);
  const wildcard = ~mask >>> 0;
  const network = (ip & mask) >>> 0;
  const broadcast = (network | wildcard) >>> 0;
  const small = prefix >= 31;
  const first = ip >>> 24;
  const second = (ip >>> 16) & 255;
  return {
    network: `${ipText(network)}/${prefix}`,
    broadcast: ipText(broadcast),
    firstHost: ipText(small ? network : network + 1),
    lastHost: ipText(small ? broadcast : broadcast - 1),
    usableHosts: small ? (prefix === 32 ? 1 : 2) : 2 ** (32 - prefix) - 2,
    mask: ipText(mask),
    wildcard: ipText(wildcard),
    addressClass:
      first < 128 ? 'A' : first < 192 ? 'B' : first < 224 ? 'C' : first < 240 ? 'D' : 'E',
    private:
      first === 10 ||
      (first === 172 && second >= 16 && second <= 31) ||
      (first === 192 && second === 168),
    maskBinary: [24, 16, 8, 0]
      .map((shift) => ((mask >>> shift) & 255).toString(2).padStart(8, '0'))
      .join('.'),
  };
}

/** The prefixes a subnet can be split into: one to eight bits longer. */
export function splitChoices(prefix: number): number[] {
  const choices = [];
  for (let q = prefix + 1; q <= Math.min(32, prefix + SPLIT_DEPTH); q++) choices.push(q);
  return choices;
}

/** The subnet split into `/into` ones; `null` for a /32. */
export function split({ ip, prefix }: Typed, into: number): Split | null {
  if (prefix >= 32) return null;
  const sp = Math.max(prefix + 1, Math.min(into, 32, prefix + SPLIT_DEPTH));
  const network = (ip & maskOf(prefix)) >>> 0;
  const count = 2 ** (sp - prefix);
  const size = 2 ** (32 - sp);
  const first = [];
  for (let i = 0; i < Math.min(SHOWN_SUBNETS, count); i++) {
    const n = network + i * size;
    const last = n + size - 1;
    first.push({
      network: `${ipText(n)}/${sp}`,
      range:
        size > 2
          ? `${ipText(n + 1)} – ${ipText(last - 1)
              .split('.')
              .pop()}`
          : ipText(n),
    });
  }
  return { prefix: sp, first, count, hostsEach: size > 2 ? size - 2 : size };
}

export function ipText(n: number): string {
  return [24, 16, 8, 0].map((shift) => (n >>> shift) & 255).join('.');
}

function maskOf(prefix: number): number {
  return prefix === 0 ? 0 : (0xffffffff << (32 - prefix)) >>> 0;
}

function toNumber(text: string): number | null {
  const octets = text.split('.').map(Number);
  if (octets.some((o) => o > 255)) return null;
  return ((octets[0] << 24) | (octets[1] << 16) | (octets[2] << 8) | octets[3]) >>> 0;
}
