// SPDX-License-Identifier: Apache-2.0
// What a stand-in project repeats and keeps: its schedules, the checks of its watchlist, and the rank watches made from
// a keyword a run found. Harbor Cafe repeats two checks, one of them paused, and keeps three.
import type { Project } from '@ever-pinler/runtime-api-client';
import type { ConnectionsProvider, RankWatchDraft, Schedule, WatchItem } from '@ever-pinler/runtime-api-client/api';
import { changedCheck } from './research-packs.ts';
import { type Found, idOf, nextId, notFound, now, problem, type ResearchState, start } from './research-state.ts';

const listPath = /^\/api\/v1\/projects\/[^/]+\/(schedules|watchlist)(?:\/([^/]+)(?:\/(runs|schedules))?)?$/;
const zonePath = /^\/api\/v1\/projects\/[^/]+\/time-zone$/;
const rankPath = /^\/api\/v1\/projects\/[^/]+\/runs\/([^/]+)\/observations\/(\d+)\/rank-watch$/;

export const isPlanAddress = (pathname: string) => listPath.test(pathname) || rankPath.test(pathname) || zonePath.test(pathname);

const site = 'https://harbor-cafe.example.com/';

export function schedulesOf(project: string): Schedule[] {
  const audit = { projectId: project, providerId: 'made-up-audit', capability: 'audit', createdAt: '2026-08-03T06:00:00.000Z' };
  return [
    { ...audit, id: idOf(0x5c01), input: { url: site }, intervalMinutes: 10_080, nextRunAt: '2026-12-21T06:00:00.000Z', enabled: true },
    { ...audit, id: idOf(0x5c02), input: { url: `${site}menu` }, intervalMinutes: 720, nextRunAt: '2026-12-20T18:00:00.000Z', enabled: false },
  ];
}

/** The ids of the saved checks the tests open by address. */
export const watchIds = { menu: idOf(0x5a01), question: idOf(0x5a02), keyword: idOf(0x5a03) };

export function watchesOf(project: string): WatchItem[] {
  const kept = { projectId: project, createdAt: '2026-12-01T09:00:00.000Z' };
  return [
    { ...kept, id: watchIds.menu, name: 'The menu page', kind: 'page', providerId: 'made-up-audit', capability: 'audit', input: { url: `${site}menu` } },
    {
      ...kept,
      id: watchIds.question,
      name: 'Where can I get breakfast near the harbor?',
      kind: 'prompt',
      providerId: 'made-up-answers',
      capability: 'answers',
      input: { prompt: 'Where can I get breakfast near the harbor?' },
    },
    {
      ...kept,
      id: watchIds.keyword,
      name: 'best flat white',
      kind: 'keyword',
      providerId: 'made-up-keywords',
      capability: 'rank',
      input: { keyword: 'best flat white', country: 'US', locationCode: 2840, device: 'mobile' },
      sourceRunId: idOf(0x5e01),
      sourceObservation: 3,
    },
    changedCheck(project),
  ];
}

const membersOf = (body: unknown) => (typeof body === 'object' && body !== null ? (body as Record<string, unknown>) : {});

function repeat(state: ResearchState, project: string, item: Pick<WatchItem, 'providerId' | 'capability' | 'input'>, body: unknown): Found {
  const intervalMinutes = Number(membersOf(body).intervalMinutes);
  const { at } = membersOf(body) as Pick<Schedule, 'at'>;
  const { providerId, capability, input } = item;
  const nextRunAt = new Date(Date.parse(now) + intervalMinutes * 60_000).toISOString();
  const schedule: Schedule = { id: nextId(state), projectId: project, providerId, capability, input, intervalMinutes, ...(at && { at }), nextRunAt, enabled: true, createdAt: now };
  state.schedules.unshift(schedule);
  return { status: 201, value: schedule };
}

function turnSchedule(state: ResearchState, project: string, id: string, body: unknown): Found {
  const schedule = state.schedules.find((one) => one.id === id && one.projectId === project);
  if (!schedule) return notFound('Schedule was not found.');
  schedule.enabled = membersOf(body).enabled === true;
  return { status: 200, value: schedule };
}

function actOnWatch(state: ResearchState, project: string, id: string, then: string | undefined, body: unknown): Found {
  const item = state.watches.find((one) => one.id === id && one.projectId === project);
  if (!item) return notFound('Watchlist item was not found.');
  if (then === 'schedules') return repeat(state, project, item, body);
  const { providerId, capability, input } = item;
  return start(state, project, { providerId, capability, input });
}

/** The rank suppliers that are set up, for a keyword of a run. */
function draftOf(state: ResearchState, project: Project, providers: readonly ConnectionsProvider[], run: string, place: number): RankWatchDraft | Found {
  const found = state.runs.find((one) => one.id === run && one.projectId === project.id);
  if (!found) return notFound('Source run was not found.');
  const observation = found.observations[place];
  if (!observation) return notFound('Source observation was not found.');
  const ranking = providers.filter(({ configured, capabilities }) => configured && capabilities.includes('rank'));
  return {
    keyword: observation.label,
    market: project.market,
    language: project.language,
    locationCode: null,
    providers: ranking.map(({ id, name }) => ({ id, name, devices: ['desktop', 'mobile'], countryInput: true })),
  };
}

function rankWatch(state: ResearchState, project: Project, draft: RankWatchDraft, source: { run: string; place: number }, body: unknown): Found {
  const { providerId, device } = membersOf(body);
  const supplier = draft.providers.find(({ id }) => id === providerId);
  if (!supplier) return problem(409, 'rank_provider_unavailable', 'Select a configured rank provider that supports this location.');
  if (typeof device !== 'string') return problem(400, 'bad_request', 'Select an available device.');
  const item: WatchItem = {
    id: nextId(state),
    projectId: project.id,
    name: draft.keyword,
    kind: 'keyword',
    providerId: supplier.id,
    capability: 'rank',
    input: { keyword: draft.keyword, country: draft.market, device },
    createdAt: now,
    sourceRunId: source.run,
    sourceObservation: source.place,
  };
  state.watches.unshift(item);
  return { status: 201, value: item };
}

/** The time zone a project goes by, after somebody chose it when they did. */
function answerZone(state: ResearchState, project: string, method: string, body: unknown): Found {
  const before = state.zones.get(project) ?? 'UTC';
  if (method === 'GET') return { status: 200, value: { timeZone: before, isChosen: state.zones.has(project) } };
  const timeZone = String(membersOf(body).timeZone);
  state.zones.set(project, timeZone);
  return { status: 200, value: { timeZone, isChosen: true, before } };
}

/** Answers a call about the plans of a project, or nothing when the address is not one of them. */
export function answerPlans(
  state: ResearchState,
  project: Project,
  providers: readonly ConnectionsProvider[],
  method: string,
  pathname: string,
  body: unknown,
): Found | undefined {
  if (zonePath.test(pathname)) return answerZone(state, project.id, method, body);
  const [, run, place] = rankPath.exec(pathname) ?? [];
  if (run && place) {
    const draft = draftOf(state, project, providers, run, Number(place));
    if ('status' in draft) return draft;
    return method === 'GET' ? { status: 200, value: draft } : rankWatch(state, project, draft, { run, place: Number(place) }, body);
  }
  const [, part, id, then] = listPath.exec(pathname) ?? [];
  if (part === 'schedules' && id) return turnSchedule(state, project.id, id, body);
  if (part === 'watchlist' && id) return actOnWatch(state, project.id, id, then, body);
  if (!part || method !== 'GET') return undefined;
  const kept = part === 'schedules' ? state.schedules : state.watches;
  return { status: 200, value: kept.filter((one) => one.projectId === project.id) };
}
