// Errors in a widget's screen (JavaScript), sent to the desktop app's log so
// a crash in the interface is on record like one in the app or service.

/** At most this many errors are sent per widget window. */
const MOST = 20;

/**
 * Sends every uncaught error and unhandled promise rejection on `target`
 * (the page's `window`) to `send`, naming the widget (`tool/size`).
 */
export function reportUiErrors(
  target: EventTarget,
  widget: string,
  send: (message: string) => void,
): void {
  let count = 0;
  function report(text: string) {
    count += 1;
    if (count <= MOST) send(`${widget}: ${text}`);
    else if (count === MOST + 1) send(`${widget}: more errors are not logged`);
  }
  target.addEventListener('error', (event) => {
    const e = event as ErrorEvent;
    const where = e.filename ? ` (${e.filename}:${e.lineno ?? 0})` : '';
    const stack = e.error instanceof Error && e.error.stack ? `\n${e.error.stack}` : '';
    report(`${e.message}${where}${stack}`);
  });
  target.addEventListener('unhandledrejection', (event) => {
    const reason = (event as PromiseRejectionEvent).reason;
    const text =
      reason instanceof Error ? `${reason.message}${reason.stack ? `\n${reason.stack}` : ''}` : String(reason);
    report(`unhandled rejection: ${text}`);
  });
}
