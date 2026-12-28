// SPDX-License-Identifier: Apache-2.0
// How the long table of the gallery reaches the stand-in server.
import type { ActionState, Chosen, View } from '@ever-pinler/kit-table';
import type { PeoplePage } from './people.ts';

async function read<Answer>(address: string, init?: RequestInit): Promise<Answer> {
  const response = await fetch(address, init);
  if (!response.ok) throw new Error(`The stand-in answered ${response.status}.`);
  return response.json() as Promise<Answer>;
}

const headers = { 'content-type': 'application/json' };

export type PeopleQuestion = Pick<View, 'filters' | 'sort'> & { from: number; limit: number };

/** The question goes in the body: servers on the way write addresses into their logs, and a filter can hold a name. */
export function readPeople(question: PeopleQuestion, signal: AbortSignal): Promise<PeoplePage> {
  return read('/stand-in/people', { method: 'POST', headers, body: JSON.stringify(question), signal });
}

export type RunStep = 'ask' | 'start' | 'read' | 'stop' | 'undo' | 'close';

export function callRun(step: RunStep, chosen?: Chosen): Promise<ActionState | null> {
  return read(`/stand-in/people/run?step=${step}`, { method: 'POST', headers, body: JSON.stringify({ chosen }) });
}
