// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { type DayMark, markedPlaceNear, marksOn, signsOf } from './day-marks.ts';
import { daysOf } from './days.ts';

const mark = (day: string, words = day): DayMark => ({ id: `${day} ${words}`, day, words });
const daysWith = (marks: Map<number, DayMark[]>) => [...marks].map(([place, here]) => [place, here.map(({ words }) => words)]);

test('a mark stands on its day, and one outside the axis is left out', () => {
  const days = daysOf({ from: '2026-12-01', to: '2026-12-05' });
  const marks = [mark('2026-12-04'), mark('2026-12-01'), mark('2026-12-04', 'a note'), mark('2026-11-30'), mark('2026-12-06')];
  expect(daysWith(marksOn(days, 'day', marks))).toEqual([
    [0, ['2026-12-01']],
    [3, ['2026-12-04', 'a note']],
  ]);
});

test('a week or a month has the marks of its days, the last one too', () => {
  const weeks = daysOf({ from: '2026-11-30', to: '2026-12-20', step: 'week' });
  const marks = [mark('2026-11-29'), mark('2026-11-30'), mark('2026-12-06'), mark('2026-12-07'), mark('2026-12-20'), mark('2026-12-21')];
  expect(daysWith(marksOn(weeks, 'week', marks))).toEqual([
    [0, ['2026-11-30', '2026-12-06']],
    [1, ['2026-12-07']],
    [2, ['2026-12-20']],
  ]);
  const months = daysOf({ from: '2026-11-01', to: '2027-01-31', step: 'month' });
  const inMonths = marksOn(months, 'month', [mark('2026-12-31'), mark('2027-01-01'), mark('2027-02-01')]);
  expect(daysWith(inMonths)).toEqual([
    [1, ['2026-12-31']],
    [2, ['2027-01-01']],
  ]);
});

test('signs that would touch are one, and it stands between them', () => {
  const marks = new Map([
    [10, [mark('2026-12-01')]],
    [22, [mark('2026-12-02'), mark('2026-12-02', 'a note')]],
    [60, [mark('2026-12-03')]],
  ]);
  const signs = signsOf(marks, (place) => place, 20);
  expect(signs.map(({ x, places, marks: here }) => [x, places, here.length])).toEqual([
    [16, [10, 22], 3],
    [60, [60], 1],
  ]);
});

test('sixty marks of a year on a phone never touch and none is lost', () => {
  const places = Array.from({ length: 60 }, (_, index) => index * 6);
  const marks = new Map(places.map((place) => [place, [mark('2026-12-01', String(place))]]));
  const signs = signsOf(marks, (place) => (place * 330) / 364, 20);
  expect(signs.flatMap(({ places: here }) => here)).toEqual(places);
  const gaps = signs.slice(1).map(({ x }, index) => x - (signs[index]?.x ?? 0));
  expect(Math.min(...gaps)).toBeGreaterThanOrEqual(20);
  expect(signs.length).toBeGreaterThan(5);
});

test('a point finds the nearest marked place within its reach', () => {
  const places = [3, 10, 40];
  const xAt = (place: number) => place * 2;
  expect(markedPlaceNear(places, xAt, 15, 12)).toBe(10);
  expect(markedPlaceNear(places, xAt, 8, 12)).toBe(3);
  expect(markedPlaceNear(places, xAt, 50, 12)).toBeUndefined();
  expect(markedPlaceNear([], xAt, 0, 12)).toBeUndefined();
});
