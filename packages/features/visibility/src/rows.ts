// SPDX-License-Identifier: Apache-2.0
import type { BreakdownRowView } from '@ever-pinler/runtime-api-client/api';

export const orders = ['most', 'least', 'rose', 'fell', 'answers', 'name'] as const;
export type Order = (typeof orders)[number];

/** What the order of a row stands on. */
type Row = Pick<BreakdownRowView, 'answers' | 'visibility'>;

const seen = (row: Row) => row.visibility?.value ?? 0;
/** A row whose answers nobody has read has no share, so it comes last instead of as one of 0 percent. */
const unread = (one: Row, other: Row) => Number(!one.visibility) - Number(!other.visibility);
/** By how much a row moved, where its move is larger than chance explains. */
const moved = (row: Row) => {
  const figure = row.visibility;
  if (!figure?.changed || figure.before === null || figure.before === undefined) return 0;
  return figure.value - figure.before;
};

const compare: Record<Order, (one: Row, other: Row) => number> = {
  most: (one, other) => unread(one, other) || seen(other) - seen(one),
  least: (one, other) => unread(one, other) || seen(one) - seen(other),
  rose: (one, other) => moved(other) - moved(one),
  fell: (one, other) => moved(one) - moved(other),
  answers: (one, other) => other.answers - one.answers,
  name: () => 0,
};

/** The rows in an order; two alike stand in the alphabet of the names a person reads. */
export function sorted<One extends Row>(rows: readonly One[], order: Order, name: (row: One) => string) {
  return rows.toSorted((one, other) => compare[order](one, other) || name(one).localeCompare(name(other), 'en'));
}
