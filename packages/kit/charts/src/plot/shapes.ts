// SPDX-License-Identifier: Apache-2.0

/** The most a bar is wide, so that many bars still read as bars and few do not turn into blocks. */
export const widestBar = 24;
/** The space between two segments of one bar, painted in the colour of the page. */
export const segmentGap = 2;

/**
 * A bar with round corners at the end that shows the value and square ones where it stands, as a path. The corners never
 * take more than half the bar.
 */
export function barPath(x: number, top: number, width: number, height: number, isRound: boolean): string {
  if (height <= 0 || width <= 0) return '';
  const radius = isRound ? Math.min(4, width / 2, height) : 0;
  const right = x + width;
  const bottom = top + height;
  return [
    `M${x},${bottom}`,
    `V${top + radius}`,
    `Q${x},${top} ${x + radius},${top}`,
    `H${right - radius}`,
    `Q${right},${top} ${right},${top + radius}`,
    `V${bottom}`,
    'Z',
  ].join(' ');
}
