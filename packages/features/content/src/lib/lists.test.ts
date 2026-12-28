// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@ever-pinler/runtime-api-client';
import type { ContentQueue } from '@ever-pinler/runtime-api-client/api';
import { expect, test } from 'vitest';
import { inParts, readQueue, readWhole } from './lists.ts';

const entries = (count: number) => Array.from({ length: count }, (_entry, at) => ({ id: `entry-${at + 1}` }));
const pageOf = <Item>(items: Item[], { limit, offset }: Page) => items.slice(offset, offset + limit);

test('a list of 450 entries is read to its end', async () => {
  const all = entries(450);
  const read = await readWhole(async (page) => pageOf(all, page));
  expect(read).toEqual(all);
});

test('an entry that moved while the list was read stands in it once', async () => {
  const before = entries(150);
  const after = [{ id: 'new' }, ...before];
  const read = await readWhole(async (page) => pageOf(page.offset === 0 ? before : after, page));
  expect(read).toEqual(before);
});

test('a page that cannot be read leaves no shorter list behind', async () => {
  const read = readWhole(async (page) => {
    if (page.offset > 0) throw new Error('The database did not answer.');
    return pageOf(entries(450), page);
  });
  await expect(read).rejects.toThrow('The database did not answer.');
});

test('the queue holds every headline, with the counts read last', async () => {
  const all = entries(450);
  const queueAt = (page: Page) => ({ counts: { scheduled: 450 + page.offset }, items: pageOf(all, page) }) as unknown as ContentQueue;
  const queue = await readQueue(async (page) => queueAt(page));
  expect(queue.items).toEqual(all);
  expect(queue.counts.scheduled).toBe(850);
});

test('a long list goes in parts, the last one shorter', () => {
  expect(inParts([1, 2, 3, 4, 5], 2)).toEqual([[1, 2], [3, 4], [5]]);
  expect(inParts([], 2)).toEqual([]);
});
