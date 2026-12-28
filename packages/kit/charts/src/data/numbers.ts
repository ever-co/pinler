// SPDX-License-Identifier: Apache-2.0
import type { Formats } from '@ever-pinler/runtime-strings';

/** How the numbers of a chart are written, in the options of `Intl.NumberFormat`. */
export type NumberStyle = Intl.NumberFormatOptions;

export const wholeNumbers: NumberStyle = { maximumFractionDigits: 0 };
export const shares: NumberStyle = { style: 'percent', maximumFractionDigits: 1 };
export const positions: NumberStyle = { maximumFractionDigits: 1 };

const nothing = '—';
/** Up to here an axis and a tile write every digit. */
const written = 10_000;

/** A number in full, as tooltips and tables write it. */
export function inFull(value: number | null | undefined, formats: Formats, style?: NumberStyle): string {
  if (value === null || value === undefined) return nothing;
  return formats.number(value, style);
}

/** `true` when one of the numbers is too long for an axis. All numbers of one axis are written the same way. */
export function needShortForm(values: readonly number[]): boolean {
  return values.some((value) => Math.abs(value) >= written);
}

/** A number where room is short: `12.9K`. */
export function inShort(value: number, formats: Formats, style?: NumberStyle): string {
  return formats.number(value, { ...style, notation: 'compact', maximumFractionDigits: 1 });
}

/** The numbers beside an axis: in full, or all of them short when one of them is long. */
export function axisNumbers(ticks: readonly number[], formats: Formats, style?: NumberStyle): string[] {
  const isShort = needShortForm(ticks);
  const isWhole = style?.style === 'percent' && ticks.every((tick) => Number.isInteger(Math.round(tick * 1e6) / 1e4));
  const axisStyle = isWhole ? { ...style, maximumFractionDigits: 0 } : style;
  return ticks.map((tick) => (isShort ? inShort(tick, formats, axisStyle) : formats.number(tick, axisStyle)));
}

export type Direction = 'up' | 'down' | 'same';

export interface Difference {
  direction: Direction;
  /** How much, without a sign: the direction says it. */
  amount: string;
}

/** A difference too small for the digits of its style is told by its first digit, so none reads as "Up 0%". */
function amountOf(size: number, formats: Formats, style?: NumberStyle): string {
  const amount = formats.number(size, style);
  if (size === 0 || amount !== formats.number(0, style)) return amount;
  return formats.number(size, { style: style?.style, maximumSignificantDigits: 1 });
}

/**
 * From one value to the next. `relative` gives a part of the earlier value, `12%`. `plain` gives the difference itself,
 * for positions and shares, where a percentage of a percentage misleads. Two values that read the same are the same.
 */
export function differenceOf(
  before: number,
  now: number,
  kind: 'relative' | 'plain',
  formats: Formats,
  style?: NumberStyle,
): Difference {
  const readsTheSame = formats.number(before, style) === formats.number(now, style);
  const direction = readsTheSame ? 'same' : directionOf(now - before);
  const size = Math.abs(now - before);
  // Nothing grows by a percentage from 0, so the number itself is told.
  if (kind === 'plain' || before === 0) return { direction, amount: amountOf(size, formats, style) };
  const part = size / Math.abs(before);
  const digits = part < 0.1 ? 1 : 0;
  return { direction, amount: amountOf(part, formats, { style: 'percent', maximumFractionDigits: digits }) };
}

function directionOf(change: number): Direction {
  if (change > 0) return 'up';
  if (change < 0) return 'down';
  return 'same';
}
