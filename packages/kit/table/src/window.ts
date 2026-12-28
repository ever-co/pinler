// SPDX-License-Identifier: Apache-2.0
// A long table draws only the rows a person can see, and a few around them. The rows above and below are stand-ins
// of the same height, so the scroll bar stays honest.

/** Every row of a long table is this tall, so the rows that are not drawn take known room. */
export const rowHeight = 40;
/** Up to this many rows are all drawn. */
export const drawnInFull = 120;
const around = 12;

export interface RowWindow {
  first: number;
  /** One past the last drawn row. */
  end: number;
  /** The room of the rows above and below, in pixels. */
  above: number;
  below: number;
}

export function windowOf(count: number, scrolled: number, height: number): RowWindow {
  if (count <= drawnInFull) return { first: 0, end: count, above: 0, below: 0 };
  const seen = Math.ceil(height / rowHeight);
  const top = Math.floor(Math.max(0, scrolled) / rowHeight);
  const first = Math.max(0, Math.min(top - around, count - seen - around));
  const end = Math.min(count, top + seen + around);
  return { first, end, above: first * rowHeight, below: (count - end) * rowHeight };
}
