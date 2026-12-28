// SPDX-License-Identifier: Apache-2.0

/** `null` for a place nobody measured. A count of nothing is 0. */
export type Value = number | null;

/** The place of a colour. It belongs to what is drawn and stays with it when others come and go. */
export type Slot = 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8;

export interface Series {
  id: string;
  label: string;
  /** One value for each place of the axis. */
  values: readonly Value[];
  /** Without it, the series takes the number of its place in the list. */
  slot?: Slot;
  /**
   * `rest` draws it in grey and behind the others: the period before, or everybody else. A step of the one blue is for
   * groups that have an order, where the darker one counts more.
   */
  tone?: Tone;
}

export type Tone = 'rest' | 'step3' | 'step4' | 'step5' | 'step6' | 'step7';

export const mostSeries = 8;

/** The colour of a series as the name of a class. */
export type Hue = `slot${Slot}` | Tone;

/** The colours of all series, in their order. More than eight cannot be told apart, so the ninth is refused. */
export function huesOf(series: readonly Series[]): Map<string, Hue> {
  const hues = new Map<string, Hue>();
  let free = 1;
  for (const { id, slot, tone } of series) {
    if (tone) {
      hues.set(id, tone);
      continue;
    }
    const place = slot ?? free;
    if (place > mostSeries) throw new Error('A chart tells eight series apart. Join the smallest ones, or use a table.');
    hues.set(id, `slot${place as Slot}`);
    free += 1;
  }
  return hues;
}

export const isMeasured = (value: Value | undefined): value is number => value !== null && value !== undefined;

/** The largest value there is, or undefined when nothing was measured. */
export function largest(values: Iterable<Value>): number | undefined {
  let most: number | undefined;
  for (const value of values) {
    if (!isMeasured(value)) continue;
    if (most === undefined || value > most) most = value;
  }
  return most;
}

/** The smallest value there is, or undefined when nothing was measured. */
export function smallest(values: Iterable<Value>): number | undefined {
  let least: number | undefined;
  for (const value of values) {
    if (!isMeasured(value)) continue;
    if (least === undefined || value < least) least = value;
  }
  return least;
}

/** At how many places of the axis at least one series was measured. */
export function measuredPlaces(count: number, series: readonly Series[]): number {
  let places = 0;
  for (let place = 0; place < count; place += 1) {
    if (series.some(({ values }) => isMeasured(values[place]))) places += 1;
  }
  return places;
}

export interface Range {
  first: number;
  last: number;
}

/** The places that follow each other and that `holds` is true for. */
export function rangesWhere(count: number, holds: (place: number) => boolean): Range[] {
  const ranges: Range[] = [];
  let open: Range | undefined;
  for (let place = 0; place < count; place += 1) {
    if (!holds(place)) {
      open = undefined;
      continue;
    }
    if (open) {
      open.last = place;
      continue;
    }
    open = { first: place, last: place };
    ranges.push(open);
  }
  return ranges;
}

/** Where nothing at all was measured. */
export function gapsOf(count: number, series: readonly Series[]): Range[] {
  return rangesWhere(count, (place) => series.every(({ values }) => !isMeasured(values[place])));
}

/** Measured places without a measured neighbour. A line needs two, so these are drawn as dots. */
export function lonePlaces(values: readonly Value[]): number[] {
  const ranges = rangesWhere(values.length, (place) => isMeasured(values[place]));
  return ranges.filter(({ first, last }) => first === last).map(({ first }) => first);
}
