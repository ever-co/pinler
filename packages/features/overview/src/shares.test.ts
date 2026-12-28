// SPDX-License-Identifier: Apache-2.0
import type { OverviewAnswerShare } from '@ever-pinler/runtime-api-client/api';
import { expect, test } from 'vitest';
import { partsOf } from './shares.ts';

const others = (count: number) => `${count} others`;

function company(name: string, mentions: number, own = false): OverviewAnswerShare {
  return { name, host: `${name.toLowerCase()}.test`, mentions, own };
}

const ranked = (count: number, own?: number) =>
  Array.from({ length: count }, (_, place) => company(`Company${place + 1}`, 20 - place, place + 1 === own));

test('a few companies stand each on their own, by their site or by their name', () => {
  const parts = partsOf([company('Acme', 3, true), { name: 'Cedar', host: null, mentions: 2, own: false }], others);
  expect(parts.map(({ label, value, rest }) => [label, value, rest])).toEqual([
    ['acme.test', 3, undefined],
    ['Cedar', 2, undefined],
  ]);
  expect(partsOf(ranked(6), others)).toHaveLength(6);
  expect(partsOf([], others)).toEqual([]);
});

test('the companies after the sixth stand together, and no mention is lost', () => {
  const shares = ranked(9, 1);
  const parts = partsOf(shares, others);
  expect(parts).toHaveLength(7);
  expect(parts.at(-1)).toEqual({ id: 'others', label: '3 others', value: 14 + 13 + 12, rest: true });
  const total = (values: readonly number[]) => values.reduce((sum, value) => sum + value, 0);
  expect(total(parts.map((part) => part.value))).toBe(total(shares.map((share) => share.mentions)));
});

test('the project stands on its own however seldom it is named', () => {
  const parts = partsOf(ranked(9, 9), others);
  expect(parts.map((part) => part.label)).toEqual([
    'company1.test',
    'company2.test',
    'company3.test',
    'company4.test',
    'company5.test',
    'company9.test',
    '3 others',
  ]);
});

test('two companies on one site are two parts', () => {
  const ids = partsOf([company('Acme', 3), { ...company('Acme', 2), name: 'Acme Pro' }], others).map((part) => part.id);
  expect(new Set(ids).size).toBe(2);
});
