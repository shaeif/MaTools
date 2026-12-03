import { describe, expect, it, vi } from 'vitest';
import { screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeWidgetWindow } from './fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { sampleTool } from '../../test/sample-tool';

describe('Widget window', () => {
  it('shows the tool in a card with its title and fits the window to it', async () => {
    const { window } = renderWidgetWindow(sampleTool, 'large');

    expect(screen.getByRole('region', { name: 'Sample widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Sample' })).toBeInTheDocument();
    expect(screen.getByText('Large sample screen')).toBeInTheDocument();
    await vi.waitFor(() => expect(window.recordedShows).toEqual([{ width: 376, height: 300 }]));
  });

  it('keeps the widget on top when pinned, and stops when unpinned', async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(sampleTool, 'large', {
      window: new FakeWidgetWindow({ pinned: true }),
    });
    const pin = await screen.findByRole('button', { name: 'Keep on top', pressed: true });

    await user.click(pin);
    expect(pin).toHaveAttribute('aria-pressed', 'false');
    await user.click(pin);

    expect(window.recordedPins).toEqual([false, true]);
    expect(pin).toHaveAttribute('aria-pressed', 'true');
  });
});
