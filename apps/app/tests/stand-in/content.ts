// SPDX-License-Identifier: Apache-2.0
// The content plan of the stand-in: what the articles of each project cover, and its headlines, worked out in short as
// the server does. Every query, site and story is made up.
import type {
  AddContentHeadlinesInput,
  AddContentHeadlinesResult,
  ContentHeadline,
  ContentHeadlineUpdate,
  ContentQueue,
  ContentSettings,
  ContentSettingsInput,
  SkippedHeadline,
  WriteArticleInput,
} from '@ever-pinler/runtime-api-client/api';
import type { Project } from '@ever-pinler/runtime-api-client';
import { answerArticleOf, answerArticles, endToolWriting, putArticle, type Shelf, withArticles } from './content-articles.ts';
import { articleJob, once, refusedArticle, writingPrice } from './content-writing.ts';

interface Found {
  status: number;
  value: unknown;
  policy?: string;
}

type Planned = Omit<ContentQueue['items'][number], 'position'>;

interface Kept extends Shelf {
  headlines: Planned[];
  /** The project has keyword research to suggest from. */
  researched: boolean;
}

export type ContentState = Record<string, Kept>;

const path = /^\/api\/v1\/projects\/([^/]+)\/content\/(settings|queue|suggestions|headlines|articles)(?:\/(.+))?$/;
const now = '2026-12-20T09:30:00.000Z';
const headlinesAtOnce = 100;
const mostEntries = 50;

export const isContentAddress = (pathname: string) => path.test(pathname);

const ok = (value: unknown, status = 200): Found => ({ status, value });
const refusal = (status: number, code: string, message: string): Found => ({ status, value: { status, code, message } });

let made = 0;

/** An identifier in the form of the server's. */
function nextId() {
  made += 1;
  return `00000000-0000-4000-8000-${String(made).padStart(12, '0')}`;
}

const slugOf = (headline: string) =>
  headline
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 80);

const settingsFor = (projectId: string): ContentSettings => ({
  projectId,
  revision: 0,
  audience: '',
  cover: [],
  avoid: [],
  excludedCompetitors: [],
  language: null,
  paceCount: 3,
  pacePeriod: 'week',
  autopilot: false,
  nofollowExternalLinks: true,
  followedDomains: [],
  linkRefreshDays: 7,
  linkRefreshDueAt: null,
  createdAt: null,
  updatedAt: null,
});

export const createContent = (projects: readonly Project[]): ContentState =>
  Object.fromEntries(
    projects.map(({ id }) => [id, { settings: settingsFor(id), headlines: [], articles: [], asked: new Map(), researched: id === 'harbor-cafe' }]),
  );

function planned(projectId: string, headline: string, values: Partial<Planned> = {}): Planned {
  return {
    id: nextId(),
    projectId,
    headline,
    slug: slugOf(headline),
    brief: null,
    keyword: null,
    origin: 'added',
    evidence: null,
    source: null,
    state: 'scheduled',
    prioritized: false,
    scheduledAt: now,
    decidedAt: now,
    createdAt: now,
    updatedAt: now,
    writing: null,
    ...values,
  };
}

// ---- The queue

const isQueued = ({ state }: Planned) => state === 'scheduled' || state === 'writing';
const isOpen = (headline: Planned) => headline.state === 'suggested' || isQueued(headline);

function queueOf({ settings, headlines }: Kept, query: URLSearchParams): ContentQueue {
  const queued = headlines.filter(isQueued);
  const inOrder = [...queued.filter(({ prioritized }) => prioritized), ...queued.filter(({ prioritized }) => !prioritized)];
  const offset = Number(query.get('offset') ?? 0);
  const limit = Number(query.get('limit') ?? 50);
  const count = (state: Planned['state']) => headlines.filter((one) => one.state === state).length;
  return {
    pace: { count: settings.paceCount, period: settings.pacePeriod },
    autopilot: settings.autopilot,
    counts: {
      suggested: count('suggested'),
      scheduled: count('scheduled'),
      prioritized: queued.filter(({ prioritized }) => prioritized).length,
      writing: count('writing'),
      written: count('written'),
      declined: count('declined'),
    },
    items: inOrder.map((headline, at) => ({ ...headline, position: at + 1 })).slice(offset, offset + limit),
  };
}

/**
 * The writing under way ends, as the worker ends it: the draft is there and the headline leaves the queue, or the
 * attempt failed and the headline waits again. A mini-tool that is being written ends the same way.
 */
export function endWriting(state: ContentState, project: string, hasFailed: boolean) {
  const kept = state[project];
  if (!kept) return;
  for (const headline of kept.headlines.filter((one) => one.state === 'writing')) {
    if (!hasFailed) putArticle(kept, headline, { markdown: 'A deposit is fair when it is small.' }, 'pinler');
    else if (headline.writing) {
      Object.assign(headline, { state: 'scheduled', writing: { ...headline.writing, state: 'failed', error: refusedArticle, finishedAt: now } });
    }
  }
  endToolWriting(kept, hasFailed);
}

const isBusy = 'Pinler is already writing this headline.';

function write(kept: Kept, headline: Planned, { writerId }: WriteArticleInput, key: string | undefined): Found {
  const known = key !== undefined && kept.asked.has(key);
  if (!known && headline.state === 'writing') return refusal(409, 'being_written', isBusy);
  const job = once(kept.asked, key, () => {
    const started = articleJob(headline.id, writerId);
    Object.assign(headline, { state: 'writing', writing: started });
    return started;
  });
  return ok(job, 202);
}

// ---- The rules of a headline

const wordsOf = (headline: string) => headline.toLowerCase().replace(/[^a-z0-9]+/g, ' ').trim();

function ruleBroken(kept: Kept, headline: string): Pick<SkippedHeadline, 'code' | 'reason'> | undefined {
  const words = wordsOf(headline);
  if (!words) return { code: 'empty-headline', reason: 'Give the headline some words.' };
  const { avoid, excludedCompetitors } = kept.settings;
  const topic = avoid.find((one) => words.includes(wordsOf(one)));
  if (topic) return { code: 'avoided-topic', reason: `The settings avoid "${topic}".` };
  const name = excludedCompetitors.find((one) => words.includes(wordsOf(one)));
  if (name) return { code: 'excluded-competitor', reason: `The settings exclude "${name}".` };
  const same = kept.headlines.find((one) => isOpen(one) && wordsOf(one.headline) === words);
  if (same) return { code: 'duplicate-headline', reason: `The queue already has "${same.headline}".` };
  return undefined;
}

function add(kept: Kept, projectId: string, { headlines }: AddContentHeadlinesInput): Found {
  if (headlines.length > headlinesAtOnce) return refusal(422, 'invalid', `Send at most ${headlinesAtOnce} headlines at once.`);
  const result: AddContentHeadlinesResult = { inserted: [], skipped: [], summary: { inserted: 0, skipped: 0 } };
  for (const [index, { headline }] of headlines.entries()) {
    const broken = ruleBroken(kept, headline);
    if (broken) {
      result.skipped.push({ index, headline: headline || null, ...broken });
      continue;
    }
    const added = planned(projectId, headline);
    kept.headlines.push(added);
    result.inserted.push(added);
  }
  result.summary = { inserted: result.inserted.length, skipped: result.skipped.length };
  return ok(result);
}

const ideas: [headline: string, evidence: Partial<NonNullable<ContentHeadline['evidence']>>][] = [
  ['Best salon booking apps', { kind: 'keyword-gap', keyword: 'best salon booking apps', volume: 1200, difficulty: 19.6, competitor: 'rival.example', position: 3 }],
  ['Salon deposit policy', { kind: 'keyword', keyword: 'salon deposit policy', volume: 320, difficulty: 11 }],
  ['Salon gift cards', { kind: 'keyword-suggestion', keyword: 'salon gift cards' }],
  ['Acme Booking reviews', { kind: 'keyword', keyword: 'acme booking reviews', volume: 90 }],
];

function suggested(projectId: string, [headline, evidence]: (typeof ideas)[number]): Planned {
  const nothing = { runId: nextId(), kind: 'keyword', keyword: headline.toLowerCase(), volume: null, difficulty: null, intent: null };
  const undecided = { state: 'suggested', origin: 'suggested', scheduledAt: null, decidedAt: null } as const;
  return planned(projectId, headline, { ...undecided, evidence: { ...nothing, ...evidence } });
}

function suggest(kept: Kept, projectId: string): Found {
  const noResearch = 'Run keyword research or a keyword gap first. Suggestions come from its results.';
  if (!kept.researched) return refusal(409, 'no_keyword_research', noResearch);
  const available = ideas.filter(([headline]) => !kept.headlines.some((one) => one.headline === headline));
  const passed = available.filter(([headline]) => !ruleBroken(kept, headline));
  const inserted = passed.map((idea) => suggested(projectId, idea));
  if (kept.settings.autopilot) for (const one of inserted) Object.assign(one, { state: 'scheduled', scheduledAt: now });
  kept.headlines.push(...inserted);
  const refused = available.length - passed.length;
  return ok({ inserted, summary: { inserted: inserted.length, available: available.length, refused, runs: 1 } });
}

function change(kept: Kept, headline: Planned, input: ContentHeadlineUpdate): Found {
  const taken = kept.headlines.some((one) => one !== headline && isOpen(one) && one.slug === input.slug);
  if (taken) return refusal(409, 'headline_taken', 'Another open headline already uses this wording or slug.');
  Object.assign(headline, input);
  return ok(headline);
}

function answerHeadlines(kept: Kept, projectId: string, method: string, rest: string, query: URLSearchParams, body: unknown, key?: string): Found {
  if (!rest && method === 'POST') return add(kept, projectId, body as AddContentHeadlinesInput);
  if (!rest) {
    const offset = Number(query.get('offset') ?? 0);
    const wanted = kept.headlines.filter(({ state }) => state === (query.get('state') ?? state));
    return ok(wanted.slice(offset, offset + Number(query.get('limit') ?? 50)));
  }
  const [id, action] = rest.split('/');
  const headline = kept.headlines.find((one) => one.id === id);
  if (!headline) return refusal(404, 'not_found', 'Headline was not found.');
  const ofItsArticle = answerArticleOf(kept, headline, method, action, body);
  if (ofItsArticle) return ofItsArticle;
  if (action === 'writing') return ok(writingPrice(query.get('writerId') ?? '', headline.headline));
  if (action === 'write') return write(kept, headline, body as WriteArticleInput, key);
  if (method === 'PATCH') return change(kept, headline, body as ContentHeadlineUpdate);
  if (action === 'schedule') Object.assign(headline, { state: 'scheduled', scheduledAt: now, decidedAt: now });
  if (action === 'decline') Object.assign(headline, { state: 'declined', prioritized: false, decidedAt: now });
  return ok(headline);
}

function saveSettings(kept: Kept, input: ContentSettingsInput): Found {
  const lists = [input.cover, input.avoid, input.excludedCompetitors, input.followedDomains];
  if (lists.some((list) => (list?.length ?? 0) > mostEntries)) return refusal(422, 'invalid', 'A list holds at most 50 entries.');
  if (input.followedDomains?.some((site) => !site.includes('.'))) {
    return refusal(422, 'invalid', 'Give each site as a domain name, such as example.org.');
  }
  Object.assign(kept.settings, input, { revision: kept.settings.revision + 1, updatedAt: now });
  return ok(kept.settings);
}

export function answerContent(state: ContentState, method: string, url: URL, body: unknown, isViewer = false, key?: string): Found {
  const [, project = '', part, rest = ''] = path.exec(url.pathname) ?? [];
  const kept = state[project];
  if (!kept) return refusal(404, 'not_found', 'Project was not found.');
  if (isViewer && method !== 'GET') return refusal(403, 'forbidden', 'Your role can read this workspace, not change it.');
  if (part === 'queue') return ok(queueOf(kept, url.searchParams));
  if (part === 'suggestions') return suggest(kept, project);
  if (part === 'articles') return answerArticles(kept, method, rest, url.searchParams, body, key);
  if (part === 'headlines') return answerHeadlines(kept, project, method, rest, url.searchParams, body, key);
  if (method === 'PUT') return saveSettings(kept, body as ContentSettingsInput);
  return ok(kept.settings);
}

// ---- The made-up situation of a plan in use

/** A plan in use: saved settings, suggestions to decide on, and a queue with one headline that is being written. */
export function withPlan(state: ContentState, project: string): ContentState {
  const kept = state[project];
  if (!kept) return state;
  Object.assign(kept.settings, {
    revision: 2,
    audience: 'Owners of small hair salons who book clients online.',
    cover: ['bookings', 'no-shows', 'deposits'],
    avoid: ['medical advice'],
    excludedCompetitors: ['Acme Booking'],
    followedDomains: ['partner.example'],
    updatedAt: now,
  });
  const job = { state: 'running', writerId: 'made-up-writer', error: null, requestedAt: now } as const;
  const source = {
    kind: 'news',
    url: 'https://news.example.com/salon-fees',
    title: 'Salons start to charge for missed visits',
    publisher: 'Example News',
    publishedAt: now,
    runId: nextId(),
  } as const;
  kept.headlines.push(
    ...ideas.slice(0, 3).map((idea) => suggested(project, idea)),
    planned(project, 'What a missed visit costs a salon', { source, prioritized: true }),
    planned(project, 'How to cut no-shows at a salon', { brief: 'Start with reminders.\nName two tools.' }),
    planned(project, 'Deposit policies clients accept', { state: 'writing', writing: job }),
    planned(project, 'Salon trends', { state: 'declined' }),
  );
  const written = ['Reminders clients answer', 'A waiting list that fills gaps', 'Opening hours that fill the chair'];
  const headlines = written.map((headline) => planned(project, headline));
  kept.headlines.push(...headlines);
  withArticles(kept, headlines);
  return state;
}

/** A plan far longer than one page: 450 headlines that wait, and 450 articles. */
export function withLongPlan(state: ContentState, project: string): ContentState {
  const kept = state[project];
  if (!kept) return state;
  for (let at = 1; at <= 450; at += 1) {
    kept.headlines.push(planned(project, `Salon question ${at}`));
    const headline = planned(project, `Salon answer ${at}`);
    kept.headlines.push(headline);
    putArticle(kept, headline, { markdown: 'A short answer.' }, 'agent');
  }
  return state;
}
