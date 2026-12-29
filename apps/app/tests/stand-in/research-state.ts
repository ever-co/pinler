// SPDX-License-Identifier: Apache-2.0
// What the parts of the research stand-in share: what it keeps, how a record is named, and a run that starts.
import type { Action, Brief, Estimate, Run, Schedule, WatchItem } from '@ever-pinler/runtime-api-client/api';

export interface ResearchState {
  runs: Run[];
  estimates: Estimate[];
  briefs: Brief[];
  schedules: Schedule[];
  watches: WatchItem[];
  actions: Action[];
  /** The time zone somebody chose for a project. */
  zones: Map<string, string>;
  /** The run each request key started. */
  started: Map<string, string>;
  /** How many records were made, for their ids. */
  made: number;
}

export interface Found {
  status: number;
  value: unknown;
}

export interface Asked {
  providerId: string;
  capability: string;
  input: Record<string, unknown>;
}

export const now = '2026-12-20T09:30:00.000Z';
export const idOf = (count: number) => `00000000-0000-4000-8000-${count.toString(16).padStart(12, '0')}`;

export const seriesOf = ({ providerId, capability, input }: Asked) => `${providerId}:${capability}:${JSON.stringify(input)}`;

export function runOf(project: string, made: Partial<Run> & Pick<Run, 'id' | 'providerId' | 'capability' | 'input' | 'createdAt'>): Run {
  const completedAt = new Date(Date.parse(made.createdAt) + 42_000).toISOString();
  return {
    projectId: project,
    status: 'completed',
    startedAt: made.createdAt,
    completedAt,
    cost: null,
    error: null,
    observations: [],
    recommendations: [],
    scheduleId: null,
    series: seriesOf(made),
    ...made,
  };
}

export const problem = (status: number, code: string, message: string): Found => ({ status, value: { status, code, message } });
export const notFound = (message: string) => problem(404, 'not_found', message);

export function nextId(state: ResearchState): string {
  state.made += 1;
  return idOf(0x6000 + state.made);
}

/** A call under a key that started a run or made a schedule before answers that one as it is now, as the server does. */
export function once(state: ResearchState, key: string | undefined, answer: () => Found): Found {
  if (!key) return answer();
  const made = state.started.get(key);
  const run = state.runs.find(({ id }) => id === made);
  if (run) return { status: 202, value: structuredClone(run) };
  const schedule = state.schedules.find(({ id }) => id === made);
  if (schedule) return { status: 201, value: structuredClone(schedule) };
  const found = answer();
  if (found.status === 201 || found.status === 202) state.started.set(key, (found.value as { id: string }).id);
  return found;
}

export function start(state: ResearchState, project: string, asked: Asked): Found {
  const run = runOf(project, { ...asked, id: nextId(state), createdAt: now, status: 'queued', startedAt: null, completedAt: null });
  state.runs.unshift(run);
  return { status: 202, value: structuredClone(run) };
}
