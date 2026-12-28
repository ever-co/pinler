// SPDX-License-Identifier: Apache-2.0
// What changed between two runs of one series.
import type { Observation } from '@ever-pinler/runtime-api-client/api';

type Value = Observation['value'];

/** A finding whose values differ between two runs. A run may hold a finding more than once, and each value counts. */
export interface ChangedFinding {
  key: string;
  observation: Observation;
  before: Value[];
  after: Value[];
}

/** The findings that differ, in the order the earlier run and then the later one hold them. */
export function changesOf(earlier: readonly Observation[], later: readonly Observation[]): ChangedFinding[] {
  const found = new Map<string, ChangedFinding>();
  const collect = (observations: readonly Observation[], side: 'before' | 'after') => {
    for (const observation of observations) {
      const key = JSON.stringify([observation.kind, observation.label, observation.url ?? null]);
      const entry = found.get(key) ?? { key, observation, before: [], after: [] };
      entry[side].push(observation.value);
      found.set(key, entry);
    }
  };
  collect(earlier, 'before');
  collect(later, 'after');
  return [...found.values()].filter(({ before, after }) => JSON.stringify(before) !== JSON.stringify(after));
}
