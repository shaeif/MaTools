import { describe, expect, it } from 'vitest';
import { details, parseTyped, split, splitChoices } from './subnet';

// Expected values worked out by hand, as the design's calculator shows them.
describe('the subnet arithmetic', () => {
  it('reads an address with a prefix, a mask, or neither', () => {
    expect(parseTyped('192.168.50.10/24')).toEqual({ ip: 0xc0a8320a, prefix: 24 });
    expect(parseTyped(' 10.0.0.1 255.255.0.0 ')).toEqual({ ip: 0x0a000001, prefix: 16 });
    expect(parseTyped('10.0.0.1 / 8')).toEqual({ ip: 0x0a000001, prefix: 8 });
    expect(parseTyped('172.16.5.4')).toEqual({ ip: 0xac100504, prefix: 24 });
    expect(parseTyped('10.0.0.1 255.255.255.255')).toEqual({ ip: 0x0a000001, prefix: 32 });
  });

  it.each([
    '192.168.50',
    '192.168.50.256/24',
    '192.168.50.10/33',
    '192.168.50.10/0',
    '10.0.0.1 255.0.255.0',
    '10.0.0.1 0.0.0.0',
    'router',
  ])('refuses %s', (typed) => {
    expect(parseTyped(typed)).toBeNull();
  });

  it('works out a /24', () => {
    expect(details(parseTyped('192.168.50.10/24')!)).toEqual({
      network: '192.168.50.0/24',
      broadcast: '192.168.50.255',
      firstHost: '192.168.50.1',
      lastHost: '192.168.50.254',
      usableHosts: 254,
      mask: '255.255.255.0',
      wildcard: '0.0.0.255',
      addressClass: 'C',
      private: true,
      maskBinary: '11111111.11111111.11111111.00000000',
    });
  });

  it('works out a public /20 typed with a mask', () => {
    expect(details(parseTyped('8.8.20.9 255.255.240.0')!)).toMatchObject({
      network: '8.8.16.0/20',
      broadcast: '8.8.31.255',
      firstHost: '8.8.16.1',
      lastHost: '8.8.31.254',
      usableHosts: 4094,
      wildcard: '0.0.15.255',
      addressClass: 'A',
      private: false,
    });
  });

  it('knows the private ranges by their edges', () => {
    expect(details(parseTyped('172.16.0.1/12')!).private).toBe(true);
    expect(details(parseTyped('172.31.255.1/12')!).private).toBe(true);
    expect(details(parseTyped('172.32.0.1/12')!).private).toBe(false);
    expect(details(parseTyped('10.1.2.3/8')!)).toMatchObject({ addressClass: 'A', private: true });
    expect(details(parseTyped('172.20.1.1/16')!).addressClass).toBe('B');
  });

  it('has two usable hosts on a /31 and one on a /32', () => {
    expect(details(parseTyped('10.0.0.6/31')!)).toMatchObject({
      network: '10.0.0.6/31',
      firstHost: '10.0.0.6',
      lastHost: '10.0.0.7',
      usableHosts: 2,
    });
    expect(details(parseTyped('10.0.0.6/32')!)).toMatchObject({
      firstHost: '10.0.0.6',
      lastHost: '10.0.0.6',
      usableHosts: 1,
    });
  });

  it('splits a /24 into /26s', () => {
    expect(split(parseTyped('192.168.50.10/24')!, 26)).toEqual({
      prefix: 26,
      first: [
        { network: '192.168.50.0/26', range: '192.168.50.1 – 62' },
        { network: '192.168.50.64/26', range: '192.168.50.65 – 126' },
        { network: '192.168.50.128/26', range: '192.168.50.129 – 190' },
        { network: '192.168.50.192/26', range: '192.168.50.193 – 254' },
      ],
      count: 4,
      hostsEach: 62,
    });
  });

  it('lists the first four of many and counts them all', () => {
    const result = split(parseTyped('10.0.0.0/16')!, 24)!;
    expect(result.first.map((s) => s.network)).toEqual([
      '10.0.0.0/24',
      '10.0.1.0/24',
      '10.0.2.0/24',
      '10.0.3.0/24',
    ]);
    expect(result.count).toBe(256);
    expect(result.hostsEach).toBe(254);
  });

  it('splits into /31 and /32 pieces by address', () => {
    expect(split(parseTyped('10.0.0.0/30')!, 31)!.first).toEqual([
      { network: '10.0.0.0/31', range: '10.0.0.0' },
      { network: '10.0.0.2/31', range: '10.0.0.2' },
    ]);
  });

  it('offers splits one to eight bits longer, and none for a /32', () => {
    expect(splitChoices(24)).toEqual([25, 26, 27, 28, 29, 30, 31, 32]);
    expect(splitChoices(30)).toEqual([31, 32]);
    expect(split(parseTyped('10.0.0.1/32')!, 32)).toBeNull();
  });

  it('keeps a split within reach of the subnet', () => {
    expect(split(parseTyped('10.0.0.0/8')!, 26)!.prefix).toBe(16);
    expect(split(parseTyped('10.0.0.0/24')!, 20)!.prefix).toBe(25);
  });
});
