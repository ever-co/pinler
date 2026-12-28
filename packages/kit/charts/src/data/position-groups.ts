// SPDX-License-Identifier: Apache-2.0

/** The groups of positions people think in: the first three, the first page, and the pages after it. */
export const positionGroups = [
  { id: 'top3', from: 1, to: 3 },
  { id: 'top10', from: 4, to: 10 },
  { id: 'top20', from: 11, to: 20 },
  { id: 'top50', from: 21, to: 50 },
  { id: 'top100', from: 51, to: 100 },
] as const;

export type PositionGroup = (typeof positionGroups)[number]['id'];

/** How many keywords stood in each group. `notFound` counts those that were looked for and not found. */
export type PositionCounts = Readonly<Record<PositionGroup, number>> & { readonly notFound?: number };

/** The group of a position. Below the last group a page counts as not found. */
export function groupOf(position: number): PositionGroup | undefined {
  return positionGroups.find(({ from, to }) => position >= from && position <= to)?.id;
}

/**
 * Counts the positions of one check. `null` is a keyword that was looked for and not found. A keyword nobody looked for
 * does not belong in the list.
 */
export function countPositions(found: Iterable<number | null>): Record<PositionGroup | 'notFound', number> {
  const counts = { top3: 0, top10: 0, top20: 0, top50: 0, top100: 0, notFound: 0 };
  for (const position of found) {
    const group = position === null ? undefined : groupOf(position);
    counts[group ?? 'notFound'] += 1;
  }
  return counts;
}
