// SPDX-License-Identifier: Apache-2.0
import type { SharePart } from '@ever-pinler/kit-charts';
import type { OverviewAnswerShare } from '@ever-pinler/runtime-api-client/api';

/** So many companies stand on their own; more colours than these are hard to tell apart. */
const mostShown = 6;

const partOf = (share: OverviewAnswerShare): SharePart => ({
  id: `${share.name} ${share.host ?? ''}`,
  label: share.host ?? share.name,
  value: share.mentions,
});

/**
 * The parts of the bar: the most named companies with the project always among them, and everybody else as one grey part
 * under the label `others` gives.
 */
export function partsOf(shares: readonly OverviewAnswerShare[], others: (count: number) => string): SharePart[] {
  if (shares.length <= mostShown) return shares.map(partOf);
  const first = shares.slice(0, mostShown);
  const own = shares.find((share) => share.own);
  if (own && !first.includes(own)) first[mostShown - 1] = own;
  const rest = shares.filter((share) => !first.includes(share));
  const value = rest.reduce((sum, share) => sum + share.mentions, 0);
  return [...first.map(partOf), { id: 'others', label: others(rest.length), value, rest: true }];
}
