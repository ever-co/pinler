// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { namedPlaces, scaleFor } from './scale.ts';

test('amounts begin at 0 and end on a round number', () => {
  const scale = scaleFor({ values: [130, null, 182], height: 200 });
  expect(scale.ticks).toEqual([0, 50, 100, 150, 200]);
  expect(scale.at(0)).toBe(200);
  expect(scale.at(200)).toBe(0);
});

test('counts have no half lines, and nothing but zeros still makes an axis', () => {
  expect(scaleFor({ values: [0, 1, 2], height: 100 }).ticks).toEqual([0, 1, 2]);
  const flat = scaleFor({ values: [0, 0], height: 100 });
  expect(flat.at(0)).toBe(100);
  expect(flat.ticks).toEqual([0, 1]);
});

test('position 1 stands at the top and 0 does not exist', () => {
  const scale = scaleFor({ values: [3, 48, null, 12], height: 240, ranks: true });
  expect(scale.at(1)).toBe(0);
  expect(scale.at(48)).toBe(240);
  expect(scale.ticks[0]).toBe(1);
  expect(scale.ticks).not.toContain(0);
});

test('a share ends at the whole, and a line may begin close to its values', () => {
  expect(scaleFor({ values: [0.2, 0.31], height: 100, end: 1 }).at(1)).toBe(0);
  const close = scaleFor({ values: [90.2, 94.6], height: 100, close: true });
  expect(close.ticks[0]).toBe(90);
});

test('the last place has a name and the names keep their distance', () => {
  expect(namedPlaces(30, 720)).toEqual([2, 5, 8, 11, 14, 17, 20, 23, 26, 29]);
  expect(namedPlaces(7, 300)).toEqual([0, 2, 4, 6]);
  expect(namedPlaces(1, 300)).toEqual([0]);
  expect(namedPlaces(0, 300)).toEqual([]);
});
