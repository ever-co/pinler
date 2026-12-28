// SPDX-License-Identifier: Apache-2.0
import { useCache } from '@ever-pinler/runtime-data';
import { keys } from './keys.ts';

/** Reads the plan again after a change: the suggestions, the queue and its counts. */
export function usePlanRefresh(project: () => string): () => Promise<unknown> {
  const cache = useCache();
  return () => Promise.all([cache.invalidate(keys.queue(project())), cache.invalidate(keys.suggested(project()))]);
}

/** Reads the list of articles again after a change, and the queue, which an article leaves empty of its headline. */
export function useArticlesRefresh(project: () => string): () => Promise<unknown> {
  const cache = useCache();
  return () => Promise.all([cache.invalidate(keys.articles(project())), cache.invalidate(keys.queue(project()))]);
}
