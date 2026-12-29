// What the user picked and typed inside a tool (its tab, an address to
// trace, filters), kept on this PC so the tool comes back as it was left:
// after closing the widget, quitting MaTools or an update.
//
// Not for passwords, nor for changes to the PC that weren't applied yet: an
// old address or route left in a form could be applied by mistake.

const PREFIX = 'matools.remember.';

/** What was kept under `key`; `undefined` if nothing (readable) was. */
export function recall(key: string): unknown {
  try {
    const text = localStorage.getItem(PREFIX + key);
    return text === null ? undefined : JSON.parse(text);
  } catch {
    return undefined;
  }
}

/** Keeps `value` under `key`; `undefined` forgets it. */
export function store(key: string, value: unknown): void {
  try {
    if (value === undefined) localStorage.removeItem(PREFIX + key);
    else localStorage.setItem(PREFIX + key, JSON.stringify(value));
  } catch {
    // Without storage the tool only starts fresh next time.
  }
}

/** Whether `value` has the shape of `like`: the same types, field by field. */
function sameShape(value: unknown, like: unknown): boolean {
  if (typeof value !== typeof like || Array.isArray(value) !== Array.isArray(like)) return false;
  if (value === null || like === null) return value === like;
  if (typeof like !== 'object' || Array.isArray(like)) return true;
  return Object.entries(like as object).every(([field, inner]) =>
    sameShape((value as Record<string, unknown>)[field], inner),
  );
}

export const isText = (value: unknown): value is string => typeof value === 'string';
export const isNumber = (value: unknown): value is number =>
  typeof value === 'number' && Number.isFinite(value);
export const oneOf =
  <T>(...choices: readonly T[]) =>
  (value: unknown): value is T =>
    choices.includes(value as T);

/**
 * Keeps a piece of a screen's state: puts back what was kept, then keeps
 * every change. Call it while the component is set up. `key` starts with the
 * tool id. What was kept is used only if `ok` accepts it (by default: it has
 * the shape of the starting value), since an older or newer MaTools may have
 * written it. Returns whether something was put back.
 */
export function keep<T>(
  key: string,
  get: () => T | undefined,
  set: (value: T) => void,
  ok?: (value: unknown) => boolean,
): boolean {
  const kept = recall(key);
  const restored = kept !== undefined && (ok ? ok(kept) : sameShape(kept, get()));
  if (restored) set(kept as T);
  let last = JSON.stringify(get());
  $effect(() => {
    const value = get();
    const now = JSON.stringify(value);
    // Starting values aren't kept, so a later version can change them.
    if (now === last) return;
    last = now;
    store(key, value);
  });
  return restored;
}

/** A Map whose entries are kept, for what every size of a widget shares. */
export class KeptMap extends Map<string, unknown> {
  override get(key: string): unknown {
    return super.has(key) ? super.get(key) : recall(key);
  }

  override set(key: string, value: unknown): this {
    store(key, value);
    return super.set(key, value);
  }
}
