// SPDX-License-Identifier: Apache-2.0
// What happened on single days, for the signs under a plot: an e-mail went out, an entry went live, somebody wrote a note.
import type { Day, Step } from './days.ts';

export interface DayMark {
  id: string;
  /** The day it happened, also where the axis goes by weeks or months. */
  day: Day;
  /** What a person reads: "Entry live on Example Directory". */
  words: string;
  /** `note` for what somebody wrote down by hand. */
  kind?: 'happened' | 'note';
}

const isInMonth = (day: Day, month: Day) => day.slice(0, 7) === month.slice(0, 7);
const daysBetween = (from: Day, to: Day) => (Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / 86_400_000;

/** Whether a day belongs to the day, week or month that begins at this place of the axis. */
function isOf(day: Day, place: Day, step: Step): boolean {
  if (step === 'day') return day === place;
  if (step === 'month') return isInMonth(day, place);
  const after = daysBetween(place, day);
  return after >= 0 && after < 7;
}

/** The marks of each place that has some, in the order of their days. What lies outside the axis is left out. */
export function marksOn(days: readonly Day[], step: Step, marks: readonly DayMark[]): Map<number, DayMark[]> {
  const byPlace = new Map<number, DayMark[]>();
  const inOrder = marks.toSorted((one, other) => one.day.localeCompare(other.day));
  for (const mark of inOrder) {
    // Days are written so that their order is the order of their texts.
    const place = days.findLastIndex((day) => day <= mark.day);
    const start = days[place];
    if (start === undefined || !isOf(mark.day, start, step)) continue;
    byPlace.set(place, [...(byPlace.get(place) ?? []), mark]);
  }
  return byPlace;
}

/** One sign under the plot. It stands for one mark, or for several that are too close to be told apart. */
export interface Sign {
  x: number;
  places: number[];
  marks: DayMark[];
}

/** The signs of all marks, never two closer than `apart` pixels. */
export function signsOf(marks: ReadonlyMap<number, readonly DayMark[]>, xAt: (place: number) => number, apart: number): Sign[] {
  const signs: Sign[] = [];
  const places = [...marks.keys()].sort((one, other) => one - other);
  for (const place of places) {
    const x = xAt(place);
    const here = marks.get(place) ?? [];
    const open = signs.at(-1);
    if (!open || x - open.x >= apart) {
      signs.push({ x, places: [place], marks: [...here] });
      continue;
    }
    // In the middle of its places, so that it stands where most of them are.
    open.x = (open.x * open.places.length + x) / (open.places.length + 1);
    open.places.push(place);
    open.marks.push(...here);
  }
  return signs;
}

/** The marked place nearest to a point, when one is within `reach` pixels. */
export function markedPlaceNear(places: Iterable<number>, xAt: (place: number) => number, x: number, reach: number): number | undefined {
  let nearest: number | undefined;
  for (const place of places) {
    const away = Math.abs(xAt(place) - x);
    const best = nearest === undefined ? reach : Math.abs(xAt(nearest) - x);
    if (away < best || (nearest === undefined && away === reach)) nearest = place;
  }
  return nearest;
}
