// SPDX-License-Identifier: Apache-2.0
import { compose } from '@ever-pinler/contract-feature';
import { listPages } from '@ever-pinler/shell/page-list';
import { expect, test } from 'vitest';
import { pagesOfToday } from '../tests/pages-of-today.ts';
import { readTestFeatures } from './features.ts';

test('every page of today keeps its address and its title', async () => {
  const { pages } = listPages(compose(await readTestFeatures()));
  const titles = new Map(pages.map(({ path, title }) => [path, title]));
  const now = pagesOfToday.map(([address]) => [address, titles.get(address)]);
  expect(now).toEqual(pagesOfToday);
});
