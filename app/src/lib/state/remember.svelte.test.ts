import { flushSync } from 'svelte';
import { describe, expect, it } from 'vitest';
import { keep, KeptMap, oneOf, recall, store } from './remember.svelte';

/** A tool with one kept value, as a component would hold it. */
function open<T>(key: string, start: T, ok?: (value: unknown) => boolean) {
  let value: T = $state(start);
  let restored = false;
  const close = $effect.root(() => {
    restored = keep(
      key,
      () => value,
      (kept: T) => (value = kept),
      ok,
    );
  });
  flushSync();
  return {
    restored,
    close,
    get value() {
      return value;
    },
    change(next: T) {
      value = next;
      flushSync();
    },
  };
}

describe('What a tool remembers', () => {
  it('comes back the next time the tool opens', () => {
    const first = open('sample.tab', 'one');
    expect(first.restored).toBe(false);
    first.change('two');
    first.close();

    const second = open('sample.tab', 'one');
    expect(second.restored).toBe(true);
    expect(second.value).toBe('two');
    second.close();
  });

  it('is nothing until something changes', () => {
    open('sample.tab', 'one').close();

    expect(recall('sample.tab')).toBeUndefined();
  });

  it('is ignored when it cannot be read or is no longer a choice', () => {
    localStorage.setItem('matools.remember.sample.tab', '{broken');
    expect(open('sample.tab', 'one').value).toBe('one');

    store('sample.tab', 'gone');
    expect(open('sample.tab', 'one', oneOf('one', 'two')).value).toBe('one');
  });

  it('is ignored when it has another shape than the starting value', () => {
    store('sample.filters', { alive: 'yes' });
    expect(open('sample.filters', { alive: true }).value).toEqual({ alive: true });

    store('sample.filters', { alive: false });
    expect(open('sample.filters', { alive: true }).value).toEqual({ alive: false });
  });

  it('is shared by every size of a widget', () => {
    new KeptMap().set('sample.adapter', 'eth0');

    expect(new KeptMap().get('sample.adapter')).toBe('eth0');
    expect(new KeptMap().get('sample.other')).toBeUndefined();
  });
});
