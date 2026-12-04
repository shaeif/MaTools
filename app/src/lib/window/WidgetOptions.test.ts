import { describe, expect, it, vi } from 'vitest';
import { screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeWidgetWindow } from './fake-window';
import { FakeServiceClient } from '../service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { sampleTool } from '../../test/sample-tool';
import { tools } from '../../widgets/registry';

async function openOptions(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('button', { name: 'More options' }));
  return screen.getByRole('group', { name: 'Widget options' });
}

describe('Widget options', () => {
  it('open from More options and close with Escape, back on the button', async () => {
    const user = userEvent.setup();
    renderWidgetWindow(sampleTool, 'large');
    const more = screen.getByRole('button', { name: 'More options' });

    await user.click(more);
    expect(more).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByRole('group', { name: 'Widget options' })).toBeInTheDocument();

    await user.keyboard('{Escape}');
    expect(screen.queryByRole('group', { name: 'Widget options' })).not.toBeInTheDocument();
    expect(more).toHaveFocus();
    expect(more).toHaveAttribute('aria-expanded', 'false');
  });

  it('switch the widget to another of its sizes', async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(sampleTool, 'large');
    const options = await openOptions(user);
    const sizes = within(options).getByRole('radiogroup', { name: 'Size' });
    expect(within(sizes).getByRole('radio', { name: 'Large' })).toBeChecked();
    expect(within(sizes).queryByRole('radio', { name: 'Medium' })).not.toBeInTheDocument();

    await user.click(within(sizes).getByRole('radio', { name: 'Small' }));

    expect(await screen.findByText('Small sample screen')).toBeInTheDocument();
    expect(window.recordedSizes).toEqual(['small']);
    await vi.waitFor(() =>
      expect(window.recordedShows.at(-1)).toEqual({ width: 180, height: 180 }),
    );
  });

  it('offer no size choice for a tool with one size', async () => {
    const user = userEvent.setup();
    renderWidgetWindow(tools.toolbox, 'large');

    const options = await openOptions(user);

    expect(within(options).queryByRole('radiogroup', { name: 'Size' })).not.toBeInTheDocument();
  });

  it('close the widget without asking the service to stop anything', async () => {
    const user = userEvent.setup();
    const service = new FakeServiceClient();
    const { window } = renderWidgetWindow(sampleTool, 'large', { service });
    const options = await openOptions(user);

    await user.click(within(options).getByRole('button', { name: 'Close widget' }));

    expect(window.recordedCloses).toBe(1);
    expect(service.recordedStarts).toBe(0);
  });

  it('close the widget with the × at the top right, without stopping anything', async () => {
    const user = userEvent.setup();
    const service = new FakeServiceClient();
    const { window } = renderWidgetWindow(sampleTool, 'large', { service });
    const titleBar = screen.getByRole('banner');

    await user.click(within(titleBar).getByRole('button', { name: 'Close widget' }));

    expect(window.recordedCloses).toBe(1);
    expect(service.recordedStarts).toBe(0);
  });

  it('switch restoring widgets at sign-in off', async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(sampleTool, 'large');
    const options = await openOptions(user);
    const restore = within(options).getByRole('checkbox', { name: 'Restore widgets at sign-in' });
    await vi.waitFor(() => expect(restore).toBeChecked());

    await user.click(restore);

    expect((await window.state()).preferences.restoreAtSignIn).toBe(false);
    expect(restore).not.toBeChecked();
  });

  it('override the theme for every widget', async () => {
    const user = userEvent.setup();
    const { window } = renderWidgetWindow(sampleTool, 'large', {
      window: new FakeWidgetWindow({ preferences: { theme: 'system' } }),
    });
    const options = await openOptions(user);
    const theme = within(options).getByRole('radiogroup', { name: 'Theme' });
    await vi.waitFor(() =>
      expect(within(theme).getByRole('radio', { name: 'Match Windows' })).toBeChecked(),
    );

    await user.click(within(theme).getByRole('radio', { name: 'Dark' }));

    expect((await window.state()).preferences.theme).toBe('dark');
    expect(within(theme).getByRole('radio', { name: 'Dark' })).toBeChecked();
  });
});
