// SPDX-License-Identifier: Apache-2.0
import { type DefaultOptions, QueryClient } from '@tanstack/query-core';
import { createContext, onCleanup, onSettled, untrack, useContext } from 'solid-js';
import type { Cache, Key, ScopeSettings } from './contract.ts';

const freshInWorkspace = 15_000;

type ReadHabits = NonNullable<DefaultOptions['queries']>;

// The habits of the old app: the workspace frame set them once (`components/workspace.tsx:92-95`); the print, shared and
// invitation pages kept the library defaults, so their data is old at once and read again on focus.
function readHabits(settings: Omit<ScopeSettings, 'children'>): ReadHabits {
  const habits: ReadHabits = {
    retry: false,
    refetchOnReconnect: true,
    // The server may be this computer, so a call is made even when the browser says it is offline.
    networkMode: 'always',
  };
  if (settings.keepNothing) return { ...habits, gcTime: 0 };
  if (settings.outsideWorkspace) return habits;
  return { ...habits, staleTime: freshInWorkspace, refetchOnWindowFocus: false };
}

function createClient(settings: Omit<ScopeSettings, 'children'>): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: readHabits(settings),
      mutations: { retry: false, networkMode: 'always' },
    },
  });
}

const ClientContext = createContext<QueryClient>();

/** For this package only. Screens use `query`, `mutation` and `useCache`. */
export function useClient(): QueryClient {
  return useContext(ClientContext);
}

/** What was read below this element is kept here and nowhere else. */
export function DataScope(props: ScopeSettings) {
  const client = createClient(
    untrack(() => ({ outsideWorkspace: props.outsideWorkspace === true, keepNothing: props.keepNothing === true })),
  );
  onSettled(() => {
    client.mount();
    return () => client.unmount();
  });
  onCleanup(() => client.clear());
  return <ClientContext value={client}>{props.children}</ClientContext>;
}

export function useCache(): Cache {
  const client = useClient();
  return {
    invalidate: (key) => client.invalidateQueries({ queryKey: key }),
    write: (key, value) => void client.setQueryData(key, value),
    peek<Data>(key: Key) {
      return client.getQueryData<Data>(key);
    },
    remove: (key) => client.removeQueries({ queryKey: key }),
    clear: () => client.clear(),
  };
}
