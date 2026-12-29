// SPDX-License-Identifier: Apache-2.0
// The research of the stand-in projects. Harbor Cafe has 26 runs: one of each kind of answer, then the weekly audits
// before them. Green Bikes has none. A run a test starts is queued at first, then runs, then has what it found.
import type { Project } from '@ever-pinler/runtime-api-client';
import type {
  Brief,
  ConnectionsProvider,
  Estimate,
  Observation,
  Recommendation,
  ResearchPrice,
  Run,
  Schedule,
  WatchItem,
} from '@ever-pinler/runtime-api-client/api';
import { actionsOf, answerActions, isActionAddress } from './research-actions.ts';
import { answerCohorts, isCohortsAddress } from './research-cohorts.ts';
import { answerDashboard, isDashboardAddress } from './research-dashboard.ts';
import { answerPacks, isPackAddress } from './research-packs.ts';
import { answerPlans, isPlanAddress, schedulesOf, watchesOf } from './research-plans.ts';
import { type Asked, type Found, idOf, nextId, notFound, now, problem, type ResearchState, runOf, seriesOf, start } from './research-state.ts';

const path = /^\/api\/v1\/projects\/([^/]+)\/(runs|briefs|estimates|schedules|watchlist)(?:\/([^/]+)(?:\/compare\/([^/]+))?)?$/;
const day = 24 * 60 * 60 * 1000;

export const isResearchAddress = (pathname: string) => path.test(pathname) || isPlanAddress(pathname) || isActionAddress(pathname) || isDashboardAddress(pathname) || isPackAddress(pathname) || isCohortsAddress(pathname);

/** The ids of the runs the tests open by address. */
export const runIds = { keywords: idOf(0x5e01), audit: idOf(0x5e02), answers: idOf(0x5e03), index: idOf(0x5e04), failed: idOf(0x5e05), nothing: idOf(0x5e06), week: idOf(0x5f00), weekBefore: idOf(0x5f01) };
/** The id of the brief that is there from the start. */
export const briefIds = { audit: idOf(0x5b01) };
const scheduleId = idOf(0x5c01);

const phrases: [label: string, volume: number | null, difficulty: number, cpc: number, intent: string][] = [
  ['harbor cafe', 1900, 12, 0.4, 'navigational'],
  ['breakfast near the harbor', 1300, 28, 1.1, 'local'],
  ['cafe with a sea view', 880, 31, 0.9, 'local'],
  ['best flat white', 720, 44, 0.7, 'informational'],
  ['vegan breakfast harbor', 390, 19, 1.4, 'local'],
  ['cafe open on sunday', 320, 22, 0.8, 'local'],
  ['quiet cafe to work', 260, 17, 0.6, 'local'],
  ['harbor cafe menu', null, 8, 0.2, 'navigational'],
];

const keywords: Observation[] = phrases.map(([label, value, difficulty, cpc, intent]) => ({
  kind: 'keyword',
  label,
  value,
  details: { difficulty, cpc, intent, market: 'US' },
}));

const page = 'https://harbor-cafe.example.com/menu';
const auditFindings: Observation[] = [
  { kind: 'page-check', label: 'Title', value: 'Menu', url: page, details: { length: 4, recommendedLength: { minimum: 30, maximum: 60 } } },
  { kind: 'page-check', label: 'Description', value: null, url: page },
  { kind: 'page-check', label: 'Words on the page', value: 214, url: page },
  { kind: 'page-check', label: 'Images without a description', value: 6, url: page, details: { images: ['/img/room.jpg', '/img/cake.jpg'], checked: 9 } },
  {
    kind: 'page-text',
    label: 'First paragraph',
    value: 'We bake every morning and open at seven. Come by for a coffee before the first ferry leaves, or stay for lunch with a view of the harbor.',
    url: page,
  },
];
const auditAdvice: Recommendation[] = [
  { title: 'Write a description for the menu page', reason: 'Search engines now pick a sentence of the page by themselves.', evidence: [1], priority: 'high' },
  { title: 'Say more in the title', reason: 'One word does not tell a searcher which place this menu belongs to.', evidence: [0, 4, 0, 99], priority: 'medium' },
  { title: 'Describe the six images', reason: 'People who cannot see them, and search engines, learn nothing from them today.', evidence: [3] },
];

const answerFindings: Observation[] = [
  { kind: 'answer', label: 'Where can I get breakfast near the harbor?', value: 'Harbor Cafe opens at seven and is the closest to the ferry [1]. Pier Kitchen serves breakfast all day.' },
  {
    kind: 'citation',
    label: 'Harbor Cafe',
    value: 'Open from seven, every day.',
    url: 'https://harbor-cafe.example.com/',
    details: {
      relationship: 'project',
      matchedDomain: 'harbor-cafe.example.com',
      attachment: 'provider-marker',
      passages: [{ quote: 'Harbor Cafe opens at seven and is the closest to the ferry [1].', referenceNumber: 1 }],
      passageCount: 3,
    },
  },
  {
    kind: 'citation',
    label: 'Pier Kitchen',
    value: null,
    url: 'https://pier-kitchen.example.com/breakfast',
    details: { relationship: 'competing', attachment: 'source-list', passages: [] },
  },
  { kind: 'citation', label: 'A city guide', value: null, url: 'https://guide.example.com/harbor' },
];

const indexFindings: Observation[] = [
  { kind: 'market-source-domain', label: 'guide.example.com', value: 1240, details: { platform: 'google', aiSearchVolume: 5400 } },
  { kind: 'market-source-domain', label: 'harbor-cafe.example.com', value: 310, details: { platform: 'google' } },
  {
    kind: 'collection-receipt',
    label: 'Made-up index',
    value: 1,
    details: { scope: 'supplier-answer-index', returnedRows: 2, keyword: 'harbor cafe', dateFrom: '2026-11-01', dateTo: '2026-11-30', language: 'en', platform: 'google' },
  },
];

/** The home page, week by week: it grows by six words, and the newest check found a description and a new image. */
function weekFindings(weeksAgo: number): Observation[] {
  const url = 'https://harbor-cafe.example.com/';
  const isNewest = weeksAgo === 0;
  const checks: Observation[] = [
    { kind: 'page-check', label: 'Title', value: 'Harbor Cafe', url },
    { kind: 'page-check', label: 'Description', value: isNewest ? 'Breakfast and lunch by the harbor.' : null, url },
    { kind: 'page-check', label: 'Words on the page', value: isNewest ? 214 : 208, url },
  ];
  return isNewest ? [...checks, { kind: 'page-check', label: 'Images without a description', value: 1, url }] : checks;
}

/** What the check of the week before advised, which the newest one can show done. */
const weekAdvice: Recommendation[] = [{ title: 'Add the opening hours to the home page', reason: 'Visitors look for them first, and the page names none.', evidence: [2], priority: 'low' }];

function runsOf(project: string): Run[] {
  const weekly = Array.from({ length: 20 }, (_week, count) =>
    runOf(project, {
      id: idOf(0x5f00 + count),
      providerId: 'made-up-audit',
      capability: 'audit',
      input: { url: 'https://harbor-cafe.example.com/' },
      createdAt: new Date(Date.parse('2026-12-07T06:00:00.000Z') - count * 7 * day).toISOString(),
      observations: weekFindings(count),
      recommendations: count === 1 ? weekAdvice : [],
      scheduleId,
    }),
  );
  return [
    runOf(project, {
      id: runIds.keywords,
      providerId: 'made-up-keywords',
      capability: 'keywords',
      input: { keyword: 'harbor cafe', market: 'US' },
      createdAt: '2026-12-19T15:20:00.000Z',
      cost: { amount: 0.045, currency: 'USD' },
      observations: keywords,
      recommendations: [{ title: 'Write a page about breakfast near the harbor', reason: 'It is asked for often and few pages answer it.', evidence: [1, 4], priority: 'high' }],
    }),
    runOf(project, {
      id: runIds.audit,
      providerId: 'made-up-audit',
      capability: 'audit',
      input: { url: page, pages: 1 },
      createdAt: '2026-12-18T10:05:00.000Z',
      observations: auditFindings,
      recommendations: auditAdvice,
    }),
    runOf(project, {
      id: runIds.answers,
      providerId: 'made-up-answers',
      capability: 'answers',
      input: { prompt: 'Where can I get breakfast near the harbor?' },
      createdAt: '2026-12-17T08:00:00.000Z',
      completedAt: '2026-12-17T08:03:10.000Z',
      cost: { amount: 0.4, currency: 'USD' },
      scheduleId,
      observations: answerFindings,
    }),
    runOf(project, {
      id: runIds.index,
      providerId: 'made-up-answers',
      capability: 'market-sources',
      input: { keyword: 'harbor cafe' },
      createdAt: '2026-12-16T11:00:00.000Z',
      cost: { amount: 0.1, currency: 'USD' },
      observations: indexFindings,
    }),
    runOf(project, {
      id: runIds.failed,
      providerId: 'made-up-audit',
      capability: 'audit',
      input: { url: 'https://harbor-cafe.example.com/old-menu' },
      createdAt: '2026-12-15T13:30:00.000Z',
      status: 'failed',
      error: 'Collection was interrupted. Check supplier usage before starting another run.',
    }),
    runOf(project, {
      id: runIds.nothing,
      providerId: 'made-up-keywords',
      capability: 'keywords',
      input: { keyword: 'harbour cafe pigeon' },
      createdAt: '2026-12-14T09:00:00.000Z',
    }),
    ...weekly,
  ];
}

/** What a run found, kept under the name the server gives a brief. */
function briefOf(project: Project, run: Run, id: string): Brief {
  return {
    id,
    projectId: project.id,
    runId: run.id,
    title: `${project.name} · ${run.capability} research brief`,
    createdAt: now,
    observations: run.observations,
    recommendations: run.recommendations,
  };
}

export function createResearch(projects: readonly Project[]): ResearchState {
  const first = projects.find((project) => project.id === 'harbor-cafe');
  const runs = first ? runsOf(first.id) : [];
  return { runs, estimates: [], briefs: first ? runs.filter(({ id }) => id === runIds.audit).map((run) => briefOf(first, run, briefIds.audit)) : [], schedules: first ? schedulesOf(first.id) : [], watches: first ? watchesOf(first.id) : [], actions: actionsOf(runs), zones: new Map(), started: new Map(), made: 0 };
}

/** Refuses what the server refuses: a supplier that is not set up, an operation it does not have, and an address that is no web page. */
function refusalOf(asked: Asked, providers: readonly ConnectionsProvider[]): Found | undefined {
  const provider = providers.find(({ id }) => id === asked.providerId);
  if (!provider?.configured) return problem(409, 'conflict', 'This research provider requires configuration.');
  if (!provider.capabilities.includes(asked.capability)) return problem(400, 'bad_request', 'The selected provider does not support this capability.');
  const { url } = asked.input;
  if (typeof url === 'string' && !url.startsWith('https://')) return problem(400, 'bad_request', 'Invalid operation inputs.');
  return undefined;
}

function priceOf({ providerId, capability, input }: Asked): ResearchPrice {
  const isImport = typeof input['sample'] === 'string';
  const pages = isImport ? 0 : Number(input['pages'] ?? 1);
  return {
    providerId,
    capability,
    series: seriesOf({ providerId, capability, input }),
    meteredRuns: isImport ? 0 : 1,
    plannedCalls: capability === 'audit' ? pages : null,
    most: capability === 'audit' && !isImport ? [{ amount: pages, unit: pages === 1 ? 'supplier call' : 'supplier calls' }] : [],
    mostUsd: capability === 'audit' && !isImport ? pages * 0.002 : null,
    cost: capability === 'audit' ? { currency: 'USD', minimum: 0.002, maximum: 0.02, mean: 0.008, samples: 21 } : null,
  };
}

/** Moves a run a test started one step on, each time its page reads it. */
function moveOn(run: Run) {
  if (run.status === 'queued') {
    run.status = 'running';
    run.startedAt = now;
  } else if (run.status === 'running') {
    run.status = 'completed';
    run.completedAt = new Date(Date.parse(run.createdAt) + 3_000).toISOString();
    run.observations = auditFindings;
    run.recommendations = auditAdvice;
  }
}

function listRuns(runs: readonly Run[], url: URL): Found {
  const status = url.searchParams.get('status');
  const provider = url.searchParams.get('provider');
  const series = url.searchParams.get('series');
  const limit = Number(url.searchParams.get('limit') ?? 50);
  const offset = Number(url.searchParams.get('offset') ?? 0);
  const wanted = runs.filter((run) => (!status || run.status === status) && (!provider || run.providerId === provider) && (!series || run.series === series));
  return { status: 200, value: wanted.slice(offset, offset + limit) };
}

/** A run has one brief: asked again, the server answers the one it has. */
function prepareBrief(state: ResearchState, project: Project, runId: unknown): Found {
  const made = state.briefs.find((brief) => brief.runId === runId);
  if (made) return { status: 201, value: made };
  const run = state.runs.find((one) => one.id === runId && one.projectId === project.id);
  if (!run) return notFound('Run was not found.');
  if (run.status !== 'completed') return problem(409, 'run_not_completed', 'A completed research run is required.');
  const brief = briefOf(project, run, nextId(state));
  state.briefs.unshift(brief);
  return { status: 201, value: brief };
}

function compareRuns(runs: readonly Run[], id: string, baselineId: string): Found {
  const [current, baseline] = [id, baselineId].map((one) => runs.find((run) => run.id === one));
  if (!current || !baseline) return notFound('Run was not found.');
  const isFair = current.status === 'completed' && baseline.status === 'completed' && current.series === baseline.series;
  if (!isFair) return problem(409, 'runs_not_comparable', 'Comparisons require completed measurements of the same series.');
  return { status: 200, value: { series: current.series, current, baseline } };
}

function readAsked(body: unknown): Asked {
  const asked = typeof body === 'object' && body !== null ? (body as Partial<Asked>) : {};
  return { providerId: asked.providerId ?? '', capability: asked.capability ?? '', input: asked.input ?? {} };
}

function make(state: ResearchState, project: string, part: string, asked: Asked, body: unknown): Found {
  if (part === 'runs') return start(state, project, asked);
  const kept = { ...asked, id: nextId(state), projectId: project, createdAt: now };
  if (part === 'estimates') {
    const { mostUsd: _mostUsd, most: _most, ...price } = priceOf(asked);
    const estimate: Estimate = { ...price, id: kept.id, projectId: project, createdAt: now };
    state.estimates.unshift(estimate);
    return { status: 201, value: estimate };
  }
  if (part === 'schedules') {
    const { intervalMinutes, at } = body as Pick<Schedule, 'intervalMinutes' | 'at'>;
    const nextRunAt = new Date(Date.parse(now) + intervalMinutes * 60_000).toISOString();
    const schedule: Schedule = { ...kept, enabled: true, intervalMinutes, ...(at && { at }), nextRunAt };
    state.schedules.unshift(schedule);
    return { status: 201, value: schedule };
  }
  const { name, kind } = body as Pick<WatchItem, 'name' | 'kind'>;
  const watch: WatchItem = { ...kept, name, kind };
  state.watches.unshift(watch);
  return { status: 201, value: watch };
}

/** Answers a call of the module of research, as the server does for a project of the workspace. */
export function answerResearch(
  state: ResearchState,
  projects: readonly Project[],
  providers: readonly ConnectionsProvider[],
  method: string,
  url: URL,
  body: unknown,
): Found {
  const [, project = ''] = /^\/api\/v1\/projects\/([^/]+)\//.exec(url.pathname) ?? [];
  const [, , part = '', id, baseline] = path.exec(url.pathname) ?? [];
  const found = projects.find((one) => one.id === project);
  if (!found) return notFound('Project was not found.');
  if (isActionAddress(url.pathname)) return answerActions(state, project, method, url.pathname, body);
  if (isDashboardAddress(url.pathname)) return answerDashboard(state, project, runIds.keywords, url);
  if (isCohortsAddress(url.pathname)) return answerCohorts(project, url);
  if (isPackAddress(url.pathname)) return answerPacks(state, found, providers, url.pathname, body);
  const plan = answerPlans(state, found, providers, method, url.pathname, body);
  if (plan) return plan;
  const runs = state.runs.filter((run) => run.projectId === project);
  if (part === 'runs' && method === 'GET') {
    if (!id) return listRuns(runs, url);
    if (baseline) return compareRuns(runs, id, baseline);
    const run = runs.find((one) => one.id === id);
    if (!run) return notFound('Run was not found.');
    const read = structuredClone(run);
    moveOn(run);
    return { status: 200, value: read };
  }
  if (part === 'briefs') {
    if (method === 'POST') return prepareBrief(state, found, (body as { runId?: unknown } | null)?.runId);
    return { status: 200, value: state.briefs.filter((brief) => brief.projectId === project) };
  }
  if (method === 'POST' && (!id || id === 'price')) {
    const asked = readAsked(body);
    const refusal = refusalOf(asked, providers);
    if (refusal) return refusal;
    return id === 'price' ? { status: 200, value: priceOf(asked) } : make(state, project, part, asked, body);
  }
  return notFound('Unknown operation.');
}
