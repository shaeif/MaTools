import { describe, expect, it, vi } from 'vitest';
import { screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeWidgetWindow } from './fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { sampleTool } from '../../test/sample-tool';
import { fakeColorScheme } from '../../test/color-scheme';

/** The colour the widget card gives one of its theme variables. */
function colour(name: string): string {
  return screen.getByRole('region', { name: 'Sample widget' }).style.getPropertyValue(`--${name}`);
}

describe('Widget theme', () => {
  it('follows Windows light and dark, also when Windows switches while open', async () => {
    const windows = fakeColorScheme(false);
    renderWidgetWindow(sampleTool, 'large');

    expect(colour('card')).toBe('#FBFBFB');
    expect(colour('text')).toBe('#1B1B1B');
    expect(colour('accent')).toBe('#005FB8');

    windows.setDark(true);

    await vi.waitFor(() => expect(colour('card')).toBe('#2B2B2B'));
    expect(colour('text')).toBe('#FFFFFF');
    expect(colour('accent')).toBe('#60CDFF');
  });

  it('has Windows draw scrollbars and lists in the same theme', async () => {
    const windows = fakeColorScheme(false);
    renderWidgetWindow(sampleTool, 'large');
    const drawn = () =>
      screen.getByRole('region', { name: 'Sample widget' }).style.getPropertyValue('color-scheme');

    expect(drawn()).toBe('light');
    windows.setDark(true);
    await vi.waitFor(() => expect(drawn()).toBe('dark'));
  });

  it("uses the user's theme over Windows', until they pick Match Windows again", async () => {
    const user = userEvent.setup();
    fakeColorScheme(false);
    renderWidgetWindow(sampleTool, 'large', {
      window: new FakeWidgetWindow({ preferences: { theme: 'dark' } }),
    });
    await vi.waitFor(() => expect(colour('card')).toBe('#2B2B2B'));

    await user.click(screen.getByRole('button', { name: 'More options' }));
    await user.click(screen.getByRole('radio', { name: 'Match Windows' }));

    expect(colour('card')).toBe('#FBFBFB');
  });

  it('uses the Windows accent colour, and the new one when the user changes it', async () => {
    const windows = fakeColorScheme(false);
    const window = new FakeWidgetWindow({
      preferences: {
        accent: { light: '#C30052', lightText: '#9E0042', dark: '#FF7EB6', darkText: '#FFB3D1' },
      },
    });
    renderWidgetWindow(sampleTool, 'large', { window });
    await vi.waitFor(() => expect(colour('accent')).toBe('#C30052'));
    expect(colour('accent-text')).toBe('#9E0042');

    windows.setDark(true);
    await vi.waitFor(() => expect(colour('accent')).toBe('#FF7EB6'));
    expect(colour('accent-text')).toBe('#FFB3D1');

    window.setPreferences({
      accent: { light: '#107C10', lightText: '#0B5A0B', dark: '#6CCB5F', darkText: '#9FE095' },
    });
    await vi.waitFor(() => expect(colour('accent')).toBe('#6CCB5F'));
  });
});
