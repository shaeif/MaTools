import { describe, expect, it } from 'vitest';
import { reportUiErrors } from './ui-errors';

describe('Errors in a widget', () => {
  it('go to the app log, with the widget they happened in', () => {
    const target = new EventTarget();
    const sent: string[] = [];
    reportUiErrors(target, 'ping/large', (message) => sent.push(message));

    target.dispatchEvent(
      Object.assign(new Event('error'), {
        message: 'x is undefined',
        filename: 'Ping.svelte',
        lineno: 12,
        error: new Error('x is undefined'),
      }),
    );
    target.dispatchEvent(
      Object.assign(new Event('unhandledrejection'), { reason: new Error('no reply') }),
    );

    expect(sent).toHaveLength(2);
    expect(sent[0]).toContain('ping/large');
    expect(sent[0]).toContain('x is undefined');
    expect(sent[0]).toContain('Ping.svelte:12');
    expect(sent[1]).toContain('no reply');
  });

  it('stop being sent after many, so a loop of errors cannot fill the log', () => {
    const target = new EventTarget();
    const sent: string[] = [];
    reportUiErrors(target, 'toolbox/large', (message) => sent.push(message));

    for (let n = 0; n < 100; n++) {
      target.dispatchEvent(Object.assign(new Event('error'), { message: `error ${n}` }));
    }

    expect(sent.length).toBeLessThanOrEqual(21);
    expect(sent.at(-1)).toContain('more errors are not logged');
  });
});
