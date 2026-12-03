import type { Tool } from '../widgets/tool';
import SampleIcon from './SampleIcon.svelte';
import SampleLarge from './SampleLarge.svelte';
import SampleSmall from './SampleSmall.svelte';

/** A made-up tool with two sizes, for testing the widget window itself. */
export const sampleTool: Tool = {
  id: 'sample',
  title: 'Sample',
  label: 'Sample widget',
  icon: SampleIcon,
  sizes: {
    small: { component: SampleSmall, width: 180, height: 180 },
    large: { component: SampleLarge, width: 376, height: 300 },
  },
};
