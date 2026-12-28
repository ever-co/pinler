// SPDX-License-Identifier: Apache-2.0
import { widths } from '@ever-pinler/kit-tokens';

/**
 * Where one row stands for the sidebar: the condition of `frame.css`. Scripts ask the same one and take its opposite. A
 * second condition for the wide frame, from 801 px, leaves a gap: a window with a scale of its own can be 800.8 px
 * wide, and then neither holds.
 */
export const narrowFrame = `(max-width: ${widths.frame}px)`;
