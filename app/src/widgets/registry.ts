// Every tool that has a widget, by the name used in the page address
// `#/w/<tool>/<size>`. Add a tool here to make its widget openable (see
// "Adding a widget" in the conventions).

import { text } from '../lib/text';
import type { Tool } from './tool';
import Toolbox from './toolbox/Toolbox.svelte';
import ToolboxIcon from './toolbox/ToolboxIcon.svelte';

export const tools: Record<string, Tool> = {
  toolbox: {
    id: 'toolbox',
    title: text.toolbox.title,
    label: text.toolbox.widgetLabel,
    icon: ToolboxIcon,
    sizes: { large: { component: Toolbox, width: 376, height: 552 } },
  },
};
