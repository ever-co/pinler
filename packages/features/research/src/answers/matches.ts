// SPDX-License-Identifier: Apache-2.0
import type { Observation, Run } from '@ever-pinler/runtime-api-client/api';
import { findingId, findingsOf } from '../findings.ts';
import { figureOf, kindName, labelOf } from '../names.ts';

/** A finding that holds the words, with the place it stands on. */
export interface Match {
  id: string;
  /** The part of the address after the project. */
  path: string;
  label: string;
  /** What was found, and its figure. */
  value: string;
}

const longestLabel = 100;
const longestValue = 180;

const holds = ({ label, value, url }: Observation, words: string) =>
  [label, String(value ?? ''), url ?? ''].some((part) => part.toLowerCase().includes(words));

/** The findings that hold the words in their label, value or source, in the order of the runs. */
export function matchesOf(runs: readonly Pick<Run, 'id' | 'observations'>[], typed: string, most: number): Match[] {
  const words = typed.trim().toLowerCase();
  const matches = runs.flatMap((run) =>
    findingsOf(run.observations)
      .filter(({ observation }) => holds(observation, words))
      .map(({ number, observation }) => ({
        id: `${run.id} ${number}`,
        path: `/runs/${run.id}#${findingId(number)}`,
        label: labelOf(observation).slice(0, longestLabel),
        value: `${kindName(observation)} · ${figureOf(observation).slice(0, longestValue)}`,
      })),
  );
  return matches.slice(0, most);
}
