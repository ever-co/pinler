// SPDX-License-Identifier: Apache-2.0
// A layer that has every name and does nothing. Every case of the suite must fail against it.
import type { Cache, Change, DataLayer, Query } from '../contract.ts';

const nothingRead: Query<never> = {
  data: () => undefined,
  error: () => null,
  pending: () => true,
  loading: () => false,
  succeeded: () => false,
  failed: () => false,
  reading: () => false,
  previous: () => false,
  readAt: () => 0,
  readAgain: () => {},
};

const nothingChanged: Change<never, never> = {
  start: () => {},
  run: () => Promise.reject(new Error('The empty layer changes nothing.')),
  working: () => false,
  succeeded: () => false,
  failed: () => false,
  error: () => null,
  answer: () => undefined,
  input: () => undefined,
  reset: () => {},
};

const nothingKept: Cache = {
  invalidate: async () => {},
  write: () => {},
  peek: () => undefined,
  remove: () => {},
  clear: () => {},
};

export const emptyLayer: DataLayer = {
  DataScope: (props) => props.children,
  query: () => nothingRead,
  mutation: () => nothingChanged,
  useCache: () => nothingKept,
};
