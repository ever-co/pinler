// SPDX-License-Identifier: Apache-2.0
import { scaleLinear } from 'd3-scale';
import { largest, smallest, type Value } from './series.ts';

export interface ScaleSettings {
  /** Everything the axis has to hold. */
  values: readonly Value[];
  /** Pixels from the top to the bottom of the plot. */
  height: number;
  /** About how many lines a person should count. */
  lines?: number;
  /** The axis of positions: 1 stands at the top, and there is no 0. */
  ranks?: boolean;
  /** Where the axis ends, when that is known, as 1 for a share. */
  end?: number;
  /** Begins at the smallest value and not at 0. Only for lines: a bar or an area that does not begin at 0 lies. */
  close?: boolean;
}

export interface Scale {
  /** The place of a value, in pixels from the top. */
  at(value: number): number;
  ticks: readonly number[];
}

function rankScale({ values, height, lines = 4 }: ScaleSettings): Scale {
  const worst = Math.max(largest(values) ?? 10, 4);
  const scale = scaleLinear([1, worst], [0, height]);
  const inner = scale.ticks(lines).filter((tick) => Number.isInteger(tick) && tick > 1);
  // A line right below the first one would write over its number.
  const apart = inner.filter((tick) => scale(tick) >= height / (lines * 2));
  return { at: scale, ticks: [1, ...apart] };
}

function amountScale({ values, height, lines = 4, end, close }: ScaleSettings): Scale {
  const most = end ?? largest(values) ?? 1;
  const least = close ? (smallest(values) ?? 0) : Math.min(0, smallest(values) ?? 0);
  // With nothing but zeros the axis still needs somewhere to go.
  const top = most > least ? most : least + 1;
  const scale = scaleLinear([least, top], [height, 0]);
  if (end === undefined) scale.nice(lines);
  const isCounted = values.every((value) => value === null || Number.isInteger(value));
  const ticks = scale.ticks(lines);
  return { at: scale, ticks: isCounted ? ticks.filter(Number.isInteger) : ticks };
}

export function scaleFor(settings: ScaleSettings): Scale {
  if (settings.ranks) return rankScale(settings);
  return amountScale(settings);
}

/** Which places of a time axis get a name: evenly apart, the last one always, with at least `apart` pixels between. */
export function namedPlaces(count: number, width: number, apart = 72): number[] {
  if (count === 0) return [];
  const room = Math.max(1, Math.floor(width / apart));
  const every = Math.max(1, Math.ceil((count - 1) / room));
  const places: number[] = [];
  for (let place = count - 1; place >= 0; place -= every) places.unshift(place);
  return places;
}
