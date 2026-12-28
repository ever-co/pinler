// SPDX-License-Identifier: Apache-2.0
import { keepPreviousData, type QueryClient, QueryObserver, type QueryObserverOptions } from '@tanstack/query-core';
import { createEffect, createMemo, createSignal, onSettled, untrack } from 'solid-js';
import { useClient } from './cache.tsx';
import type { Query, QuerySettings } from './contract.ts';

function toOptions<Data>(settings: QuerySettings<Data>): QueryObserverOptions<Data> {
  const options: QueryObserverOptions<Data> = {
    queryKey: settings.key,
    queryFn: ({ signal }) => settings.read(signal),
    // Reports the read about to start from the first look, before the call went out, as the old screens showed it.
    _optimisticResults: 'optimistic',
  };
  const { poll } = settings;
  if (settings.when !== undefined) options.enabled = settings.when;
  if (settings.freshFor !== undefined) options.staleTime = settings.freshFor;
  if (settings.keepPrevious) options.placeholderData = keepPreviousData;
  if (typeof poll === 'function') options.refetchInterval = ({ state }) => poll(state.data, state.error);
  else if (poll !== undefined) options.refetchInterval = poll;
  return options;
}

/** Calls `removed` when the query the observer reads is removed or cleared from the cache. */
function whenRemoved<Data>(client: QueryClient, observer: QueryObserver<Data>, removed: () => void) {
  return client.getQueryCache().subscribe((event) => {
    const isOurs = event.type === 'removed' && event.query === observer.getCurrentQuery();
    if (isOurs) removed();
  });
}

/** Data for a screen, shared by everyone who reads the same key. */
export function query<Data>(settings: () => QuerySettings<Data>): Query<Data> {
  const client = useClient();
  const options = createMemo(() => client.defaultQueryOptions(toOptions(settings())));
  const observer = new QueryObserver<Data>(client, untrack(options));
  const [changes, setChanges] = createSignal(0);
  const state = createMemo(() => {
    changes();
    return observer.getOptimisticResult(options());
  });
  // Removing or clearing the key destroys its query without telling the observer. Setting the options again gives the
  // observer a new query, which reads at once, as the old screens did on their next render. It waits for the screen's
  // own changes of this moment, so a read never goes out with the settings from before them.
  const [removals, setRemovals] = createSignal(0);
  createEffect(
    () => ({ next: options(), removals: removals() }),
    ({ next }) => observer.setOptions(next),
  );
  onSettled(() => {
    const stopListening = observer.subscribe(() => setChanges((count) => count + 1));
    const stopWatching = whenRemoved(client, observer, () => setRemovals((count) => count + 1));
    return () => {
      stopWatching();
      stopListening();
    };
  });
  return {
    data: () => state().data,
    error: () => state().error,
    pending: () => state().isPending,
    loading: () => state().isLoading,
    succeeded: () => state().isSuccess,
    failed: () => state().isError,
    reading: () => state().isFetching,
    previous: () => state().isPlaceholderData,
    readAt: () => state().dataUpdatedAt,
    readAgain: () => void observer.refetch(),
  };
}
