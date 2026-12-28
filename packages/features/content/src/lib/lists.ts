// SPDX-License-Identifier: Apache-2.0
// Lists that are read page by page until their end.
import { type Page, readAll } from '@ever-pinler/runtime-api-client';
import type { ContentQueue } from '@ever-pinler/runtime-api-client/api';

/**
 * A whole list. While it is read, an entry can move to a page that is still to come: it stands in the list once, at the
 * place where it was seen first.
 */
export async function readWhole<Item extends { id: string }>(readPage: (page: Page) => Promise<Item[]>): Promise<Item[]> {
  const items = await readAll(readPage);
  const seen = new Set<string>();
  return items.filter(({ id }) => {
    const isNew = !seen.has(id);
    seen.add(id);
    return isNew;
  });
}

/** The writing queue with every headline in it. Its counts are those of the page that was read last. */
export async function readQueue(readPage: (page: Page) => Promise<ContentQueue>): Promise<ContentQueue> {
  const answers: ContentQueue[] = [];
  const items = await readWhole(async (page) => {
    const answer = await readPage(page);
    answers.push(answer);
    return answer.items;
  });
  return { ...answers.at(-1), items } as ContentQueue;
}

/** A list in parts of at most this size, for an operation that takes no more at once. */
export function inParts<Item>(items: readonly Item[], size: number): Item[][] {
  const count = Math.ceil(items.length / size);
  return Array.from({ length: count }, (_part, at) => items.slice(at * size, (at + 1) * size));
}
