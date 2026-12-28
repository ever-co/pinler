// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { agencyLink, agencyLinkShape, lastPage } from './agency.ts';

test('a link carries its token behind the sign no server sees', () => {
  const token = `pshr_${'aB3-_'.repeat(8)}xyz`;
  const link = new URL(agencyLink('https://pinler.example.com', 'a9e6c100-0000-4000-8000-000000000001', token));
  expect(link.pathname + link.search).toBe('/shared/agency/a9e6c100-0000-4000-8000-000000000001');
  expect(agencyLinkShape.test(link.hash.slice(1))).toBe(true);
});

test('only a whole token is one', () => {
  for (const part of ['', 'pshr_', `pshr_${'a'.repeat(42)}`, `pshr_${'a'.repeat(44)}`, `pinv_${'a'.repeat(43)}`, `pshr_${'a'.repeat(42)}=`]) {
    expect(agencyLinkShape.test(part), part).toBe(false);
  }
});

test('a list that became shorter ends on its last page', () => {
  expect([0, 1, 5, 6, 20].map((total) => lastPage(total, 5))).toEqual([0, 0, 0, 5, 15]);
});
