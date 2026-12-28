// SPDX-License-Identifier: Apache-2.0
// The mentions of the stand-in: the questions, the captured answers with the pages they cite, the prospects and the
// targeting of each project, worked out in short as the server does. A test captures an answer at an address of its own.
// Every site and address is made up, and no page is read: a made-up reading answers instead.
import type {
  BuyerQuestion,
  BuyerQuestionRoute,
  BuyerQuestionsInput,
  BuyerQuestionTracking,
  CitedPage,
  CitedPageCheck,
  ConnectionsProvider,
  OutreachTargetingInput,
  Prospect,
  ProspectReading,
  ProspectReason,
  TrackBuyerQuestionsInput,
} from '@ever-pinler/runtime-api-client/api';
import type { Project } from '@ever-pinler/runtime-api-client';
import { answerContacts, answerPitches, answerThreads, emptyPitching, type Pitching, titleOfPage, withPitches } from './pitches.ts';

interface Found {
  status: number;
  value: unknown;
}

interface CapturedAnswer {
  prompt: string;
  engine: string;
  citations: string[];
  at: string;
  runId: string;
}

interface Kept {
  domain: string;
  revision: number;
  competitors: string[];
  questions: BuyerQuestion[];
  /** The competitors a question was scheduled with, by watch: an older list takes the current one on the next confirm. */
  readAgainst: Record<string, string>;
  answers: CapturedAnswer[];
  titles: Record<string, string>;
  readings: Record<string, CitedPageCheck>;
  prospects: Prospect[];
  targeting: { revision: number; skipReasons: OutreachTargetingInput['skipReasons']; languages: string[]; blockedDomains: string[] };
  pitching: Pitching;
}

export type MentionsState = Record<string, Kept>;

const path = /^\/api\/v1\/projects\/([^/]+)\/(buyer-questions|cited-pages|prospects|outreach|pitches)(?:\/(.+))?$/;
const now = '2026-12-20T09:30:00.000Z';
const minutesInWindow = 43_200;

export const isMentionsAddress = (pathname: string) => path.test(pathname);

const ok = (value: unknown): Found => ({ status: 200, value });
const refusal = (status: number, code: string, message: string): Found => ({ status, value: { status, code, message } });
const isBelow = (host: string, site: string) => host === site || host.endsWith(`.${site}`);
const siteOf = (typed: string) => typed.trim().toLowerCase().replace(/^https?:\/\//, '').replace(/^www\./, '').replace(/\/.*$/, '');

let made = 0;

/** An identifier in the form of the server's. */
function nextId() {
  made += 1;
  return `00000000-0000-4000-8000-${String(made).padStart(12, '0')}`;
}

const pageIdOf = (url: string) => Buffer.from(url).toString('hex').padEnd(64, '0').slice(-64);

const emptyFor = (domain: string): Kept => ({
  domain,
  revision: 0,
  competitors: [],
  questions: [],
  readAgainst: {},
  answers: [],
  titles: {},
  readings: {},
  prospects: [],
  targeting: { revision: 0, skipReasons: [], languages: [], blockedDomains: [] },
  pitching: emptyPitching(),
});

export const createMentions = (projects: readonly Project[]): MentionsState =>
  Object.fromEntries(projects.map(({ id, domain }) => [id, emptyFor(domain)]));

// ---- What answers cite

function ownerOf(kept: Kept, host: string): Pick<CitedPage, 'owner' | 'competitor'> {
  if (isBelow(host, kept.domain)) return { owner: 'project', competitor: null };
  const competitor = kept.competitors.find((site) => isBelow(host, site));
  return competitor ? { owner: 'competitor', competitor } : { owner: 'other', competitor: null };
}

function citedPagesOf(kept: Kept): CitedPage[] {
  const pages = new Map<string, CitedPage>();
  for (const answer of kept.answers) {
    for (const url of answer.citations) {
      const host = new URL(url).hostname;
      const known = pages.get(url);
      const page: CitedPage = known ?? {
        pageId: pageIdOf(url),
        url,
        host,
        title: kept.titles[url] ?? null,
        citations: 0,
        questionCount: 0,
        questions: [],
        engines: [],
        ...ownerOf(kept, host),
        firstCitedAt: answer.at,
        lastCitedAt: answer.at,
        evidence: { runId: answer.runId, observation: 0 },
        check: kept.readings[url] ?? null,
      };
      page.citations += 1;
      if (!page.questions.includes(answer.prompt)) page.questions.push(answer.prompt);
      if (!page.engines.includes(answer.engine)) page.engines.push(answer.engine);
      pages.set(url, page);
    }
  }
  const listed = [...pages.values()].map((page) => ({ ...page, questionCount: page.questions.length, questions: page.questions.slice(0, 5) }));
  return listed.sort((left, right) => right.questionCount - left.questionCount);
}

function pageOf<Item>(items: readonly Item[], query: URLSearchParams) {
  const limit = Number(query.get('limit') ?? 20);
  const offset = Number(query.get('offset') ?? 0);
  return { items: items.slice(offset, offset + limit), total: items.length, limit, offset };
}

function listCitedPages(kept: Kept, query: URLSearchParams): Found {
  const owner = query.get('owner');
  const { items, ...paging } = pageOf(citedPagesOf(kept).filter((page) => !owner || page.owner === owner), query);
  return ok({ pages: items, days: Number(query.get('days') ?? 90), ...paging });
}

/** What a reading finds: a site of the reserved names never answers, and the others are read from their own words. */
function readingOf(kept: Kept, url: string): ProspectReading {
  const { hostname, pathname } = new URL(url);
  const nothing = { linksProduct: false, mentionsProduct: false, competitorsLinked: [], competitorsMentioned: [], language: null, checkedAt: now };
  if (hostname.endsWith('.invalid')) return { ...nothing, state: 'unreadable' };
  if (pathname.includes('gone')) return { ...nothing, state: 'gone' };
  const names = kept.competitors.slice(0, 1);
  return { ...nothing, state: 'found', language: 'en', mentionsProduct: pathname.includes('names-you'), competitorsLinked: names };
}

function checkCitedPage(kept: Kept, pageId: string): Found {
  const page = citedPagesOf(kept).find((one) => one.pageId === pageId);
  if (!page) return refusal(404, 'not_found', 'This page is not among the pages answers cited for this project.');
  const { language: _language, ...reading } = readingOf(kept, page.url);
  kept.readings[page.url] = reading;
  return ok({ ...page, check: reading });
}

// ---- The questions and their schedules

const changedElsewhere = 'The buyer questions changed since you opened them. Open them again, then save.';
const changedSincePreview = 'The buyer questions changed since the preview. Preview again, then schedule.';
const listOf = ({ revision, competitors, questions }: Kept) => ({ revision, competitors, questions, updatedAt: revision ? now : null });

function saveQuestions(kept: Kept, input: BuyerQuestionsInput): Found {
  if (input.revision !== kept.revision) return refusal(409, 'buyer_questions_conflict', changedElsewhere);
  const wanted = input.questions.map((question) => question.trim().replace(/\s+/g, ' '));
  const removed = kept.questions.filter(({ question }) => !wanted.includes(question));
  const running = removed.flatMap(({ routes }) => routes).filter(({ enabled }) => enabled);
  kept.questions = wanted.map((question) => kept.questions.find((one) => one.question === question) ?? { question, routes: [] });
  kept.competitors = [...new Set(input.competitors.map(siteOf))];
  kept.revision += 1;
  return ok({ ...listOf(kept), paused: running.length });
}

function suggest(kept: Kept): Found {
  if (kept.domain.startsWith('green-bikes')) {
    const message = 'Run keyword research, fill in the product profile or name competitors first. Suggestions come from them.';
    return refusal(409, 'buyer_questions_conflict', message);
  }
  const suggestions = [
    { question: 'What is the best salon booking software?', source: 'category', basis: 'Salon booking' },
    { question: 'How do I take salon bookings online?', source: 'keyword', basis: 'salon bookings online' },
    { question: 'What are the alternatives to rival.example?', source: 'competitor', basis: 'rival.example' },
  ];
  return ok({ suggestions, sources: { keywordRuns: 1, categories: 1, competitors: 1 } });
}

function track(kept: Kept, providers: readonly ConnectionsProvider[], input: TrackBuyerQuestionsInput): Found {
  const provider = providers.find(({ id }) => id === input.providerId);
  if (!provider) return refusal(404, 'not_found', 'Provider was not found.');
  if (input.confirm && input.revision !== kept.revision) return refusal(409, 'buyer_questions_conflict', changedSincePreview);
  const names = kept.competitors.join(',');
  const routeOf = (item: BuyerQuestion) => item.routes.find(({ providerId }) => providerId === input.providerId);
  const fresh = kept.questions.filter((item) => !routeOf(item));
  const known = kept.questions.filter((item) => routeOf(item));
  const outdated = known.filter((item) => kept.readAgainst[routeOf(item)?.watchId ?? ''] !== names);
  const result: BuyerQuestionTracking = {
    revision: kept.revision,
    providerId: input.providerId,
    intervalMinutes: input.intervalMinutes,
    questions: kept.questions.length,
    estimate: { meteredRuns: 1, plannedCalls: 1, cost: { currency: 'USD', minimum: 0.012, maximum: 0.02, mean: 0.015, samples: 6 } },
    toTrack: fresh.length,
    toUpdate: outdated.length,
    alreadyTracked: known.length,
    runsPer30Days: (fresh.length * minutesInWindow) / input.intervalMinutes,
    tracked: [],
    updated: [],
  };
  if (!input.confirm) return ok(result);
  const done = (item: BuyerQuestion) => {
    const { watchId = '', scheduleId = null } = routeOf(item) ?? {};
    kept.readAgainst[watchId] = names;
    return { question: item.question, watchId, scheduleId };
  };
  for (const item of fresh) item.routes.push(newRoute(input));
  return ok({ ...result, tracked: fresh.map(done), updated: outdated.map(done) });
}

const newRoute = (input: TrackBuyerQuestionsInput): BuyerQuestionRoute => ({
  watchId: nextId(),
  providerId: input.providerId,
  engine: typeof input.options?.engine === 'string' ? input.options.engine : null,
  model: null,
  scheduleId: nextId(),
  intervalMinutes: input.intervalMinutes,
  enabled: true,
  nextRunAt: now,
});

function answerQuestions(kept: Kept, providers: readonly ConnectionsProvider[], method: string, rest: string, body: unknown): Found {
  if (method === 'GET') return ok(listOf(kept));
  if (method === 'PUT') return saveQuestions(kept, body as BuyerQuestionsInput);
  if (rest === 'suggestions') return suggest(kept);
  return track(kept, providers, body as TrackBuyerQuestionsInput);
}

// ---- The prospects

const newProspect = (address: string, reasons: ProspectReason[], made: Partial<Prospect> = {}): Prospect => ({
  id: nextId(),
  address,
  host: new URL(address).hostname,
  site: false,
  title: null,
  state: 'open',
  skipReason: null,
  reasons,
  reading: null,
  createdAt: now,
  updatedAt: now,
  ...made,
});

const isLeftOut = (kept: Kept, { reasons }: Prospect) => reasons.every(({ kind }) => (kept.targeting.skipReasons as string[]).includes(kind));

function skip(prospect: Prospect, reason: string) {
  prospect.state = 'skipped';
  prospect.skipReason = reason;
}

function findProspects(kept: Kept): Found {
  const cited = citedPagesOf(kept).filter(({ owner, url }) => owner === 'other' && !kept.prospects.some(({ address }) => address === url));
  const found = cited.map((page) => {
    const count = page.questionCount;
    const detail = `Answers cite it for ${count} buyer ${count === 1 ? 'question' : 'questions'}`;
    return newProspect(page.url, [{ kind: 'cited', detail, runId: page.evidence.runId, observation: 0 }], { title: page.title });
  });
  const isKept = (prospect: Prospect) => !kept.targeting.blockedDomains.some((site) => isBelow(prospect.host, site)) && !isLeftOut(kept, prospect);
  const added = found.filter(isKept);
  const leftOut = kept.prospects.filter((prospect) => prospect.state === 'open' && isLeftOut(kept, prospect));
  for (const prospect of leftOut) skip(prospect, 'Left out by your targeting.');
  kept.prospects.unshift(...added);
  return ok({ added: added.length, updated: 0, leftOut: leftOut.length });
}

function importProspects(kept: Kept, input: { addresses: string[]; note?: string }): Found {
  const refused: { line: string; reason: string }[] = [];
  let added = 0;
  let updated = 0;
  for (const line of input.addresses) {
    const isSite = !/^https?:\/\//.test(line);
    const address = isSite ? `https://${line}/` : line.replace(/^http:/, 'https:');
    if (!URL.canParse(address) || !new URL(address).hostname.includes('.')) {
      refused.push({ line, reason: 'Not a web address.' });
      continue;
    }
    if (kept.prospects.some((one) => one.address === address)) {
      updated += 1;
      continue;
    }
    const reason: ProspectReason = { kind: 'imported', detail: input.note ?? 'Imported by hand', runId: null, observation: null };
    kept.prospects.unshift(newProspect(address, [reason], { site: isSite }));
    added += 1;
  }
  return ok({ added, updated, refused });
}

function changeProspect(kept: Kept, prospect: Prospect, input: { state: Prospect['state']; skipReason?: string }): Found {
  if (input.state === 'shortlisted') {
    const unread = 'Read the page first, so Pinler knows it is live and does not link you yet.';
    if (prospect.reading?.state !== 'found') return refusal(409, 'prospect_conflict', unread);
    const { languages } = kept.targeting;
    if (languages.length > 0 && !languages.includes(prospect.reading.language ?? '')) {
      return refusal(409, 'prospect_conflict', 'This page is in a language your targeting leaves out.');
    }
  }
  prospect.state = input.state;
  prospect.skipReason = input.skipReason ?? null;
  return ok(prospect);
}

function listProspects(kept: Kept, query: URLSearchParams): Found {
  const state = query.get('state') ?? 'open';
  const reason = query.get('reason');
  const fits = (one: Prospect) => one.state === state && (!reason || one.reasons.some(({ kind }) => kind === reason));
  const { items, ...paging } = pageOf(kept.prospects.filter(fits), query);
  const count = (wanted: Prospect['state']) => kept.prospects.filter((one) => one.state === wanted).length;
  const counts = { open: count('open'), shortlisted: count('shortlisted'), skipped: count('skipped') };
  return ok({ prospects: items, counts, ...paging });
}

function answerProspects(kept: Kept, method: string, rest: string, query: URLSearchParams, body: unknown): Found {
  if (!rest) return listProspects(kept, query);
  if (rest === 'refresh') return findProspects(kept);
  if (rest === 'import') return importProspects(kept, body as { addresses: string[]; note?: string });
  const [id = '', check, again] = rest.split('/');
  if (check === 'contacts') return answerContacts(kept, id, again === 'refresh');
  const prospect = kept.prospects.find((one) => one.id === id);
  if (!prospect) return refusal(404, 'not_found', 'This prospect is not in this project.');
  if (method === 'PATCH') return changeProspect(kept, prospect, body as { state: Prospect['state']; skipReason?: string });
  if (check === 'check') {
    prospect.reading = readingOf(kept, prospect.address);
    prospect.title ??= titleOfPage(prospect.address);
  }
  return ok(prospect);
}

// ---- The targeting

function saveTargeting(kept: Kept, { revision, ...choices }: OutreachTargetingInput): Found {
  const changed = 'The targeting changed since you opened it. Open it again, then save.';
  if (revision !== kept.targeting.revision) return refusal(409, 'targeting_conflict', changed);
  Object.assign(kept.targeting, choices, { revision: revision + 1 });
  return ok({ ...kept.targeting, updatedAt: now });
}

function block(kept: Kept, typed: readonly string[]): Found {
  const domains = [...new Set([...kept.targeting.blockedDomains, ...typed.map(siteOf)])].sort();
  kept.targeting.blockedDomains = domains;
  const covered = kept.prospects.filter(({ state, host }) => state !== 'skipped' && domains.some((site) => isBelow(host, site)));
  for (const prospect of covered) skip(prospect, 'Its site is blocked.');
  return ok({ domains, skipped: covered.length });
}

function answerOutreach(kept: Kept, method: string, rest: string, body: unknown): Found {
  if (rest === 'targeting' && method === 'GET') return ok({ ...kept.targeting, updatedAt: kept.targeting.revision ? now : null });
  if (rest === 'targeting') return saveTargeting(kept, body as OutreachTargetingInput);
  const { domains } = body as { domains: string[] };
  if (rest === 'blocked-domains') return block(kept, domains);
  kept.targeting.blockedDomains = kept.targeting.blockedDomains.filter((site) => !domains.includes(site));
  return ok({ domains: kept.targeting.blockedDomains });
}

const isTargeting = (rest: string) => rest === 'targeting' || rest.startsWith('blocked-domains');

interface Asking {
  providers: readonly ConnectionsProvider[];
  isViewer: boolean;
  /** The name of the product of a project, once it has a profile. */
  productOf: (project: string) => string | undefined;
}

/** What an operation of the section answers. A viewer reads everything and changes nothing. */
export function answerMentions(state: MentionsState, asking: Asking, method: string, url: URL, body: unknown): Found {
  const { providers, isViewer, productOf } = asking;
  const [, project = '', part, rest = ''] = path.exec(url.pathname) ?? [];
  const kept = state[project];
  if (!kept) return refusal(404, 'not_found', 'Project was not found.');
  if (isViewer && method !== 'GET') return refusal(403, 'forbidden', 'Your role in this workspace can only read.');
  if (part === 'buyer-questions') return answerQuestions(kept, providers, method, rest, body);
  if (part === 'prospects') return answerProspects(kept, method, rest, url.searchParams, body);
  if (part === 'pitches') return answerPitches(kept, method, rest, url.searchParams, body);
  if (part === 'outreach' && isTargeting(rest)) return answerOutreach(kept, method, rest, body);
  if (part === 'outreach') return answerThreads(kept, { method, rest, query: url.searchParams, body, product: productOf(project) });
  if (method === 'GET') return listCitedPages(kept, url.searchParams);
  return checkCitedPage(kept, rest.split('/')[0] ?? '');
}

/** For tests only: records an answer as a finished run does. */
export function captureAnswer(state: MentionsState, { project, prompt, citations }: { project: string; prompt: string; citations: string[] }) {
  state[project]?.answers.push({ prompt, engine: 'Recorded engine', citations, at: now, runId: nextId() });
}

// ---- The made-up situations

const promptField = { name: 'prompt', label: 'Question', type: 'textarea', required: true };
const engineField = { name: 'engine', label: 'Engine', type: 'select', options: ['Search answers', 'Chat answers'] };
const regionField = { name: 'region', label: 'Region', type: 'text', placeholder: 'us' };
const namesFields = ['brand', 'comparisonDomains'].map((name) => ({ name, label: name, type: 'text' }));

const answerRoute = (id: string, name: string, fields: unknown[], sampleFields?: string[]) =>
  ({
    id,
    name,
    kind: 'answers',
    summary: '',
    configured: true,
    enabled: true,
    capabilities: ['answers'],
    credentialFields: [],
    operations: {
      answers: { description: 'Asks the question and keeps the answer with the pages it cites.', fields, ...(sampleFields ? { sampleFields } : {}) },
    },
  }) as unknown as ConnectionsProvider;

/** The routes that answer questions: an import, which cannot ask one, and two that can. */
export const answerRoutes = (): ConnectionsProvider[] => [
  answerRoute('answer-evidence', 'Recorded answers', [promptField], ['answer', 'citations']),
  answerRoute('made-up-answers', 'Made-up answers', [promptField, engineField, regionField, ...namesFields]),
  answerRoute('second-answers', 'Second answers', [promptField, ...namesFields]),
];

const asked = [
  'Which salon booking app is best for a small salon?',
  'How do I cut salon no-shows?',
  'What does salon booking software cost?',
  'Which booking apps send reminders by text message?',
];

const citedBy: [url: string, title: string | null, questions: number][] = [
  ['https://blog.example.org/best-booking-apps', 'The 12 best booking apps for salons', 4],
  ['https://guides.example.net/salon-software', 'Salon software: a buying guide', 3],
  ['https://rival.example/pricing', 'Pricing', 3],
  ['https://harbor-cafe.example.com/features', 'Features', 2],
  ['https://forum.example.org/t/no-shows', null, 2],
  ['http://old.example.net/booking-tools', 'Booking tools compared', 1],
];

const reading = (change: Partial<CitedPageCheck>): CitedPageCheck => ({
  state: 'found',
  linksProduct: false,
  mentionsProduct: false,
  competitorsLinked: [],
  competitorsMentioned: [],
  checkedAt: '2026-12-19T16:20:00.000Z',
  ...change,
});

/** A project in use: questions on a schedule, pages that were read, and prospects in every state. */
export function withMentions(state: MentionsState, id: string): MentionsState {
  const kept = state[id];
  if (!kept) return state;
  kept.revision = 3;
  kept.competitors = ['rival.example', 'bookfast.example'];
  const input = { providerId: 'made-up-answers', options: { engine: 'Search answers' }, intervalMinutes: 20_160, confirm: true, revision: 3 };
  kept.questions = asked.map((question, place) => ({ question, routes: place < 3 ? [newRoute(input)] : [] }));
  for (const { routes } of kept.questions) for (const { watchId } of routes) kept.readAgainst[watchId] = kept.competitors.join(',');
  kept.titles = Object.fromEntries(citedBy.flatMap(([url, title]) => (title ? [[url, title]] : [])));
  kept.answers = asked.map((prompt, place) => ({
    prompt,
    engine: place % 2 ? 'Chat answers' : 'Search answers',
    citations: citedBy.filter(([, , questions]) => questions > place).map(([url]) => url),
    at: `2026-12-1${8 - place}T08:15:00.000Z`,
    runId: nextId(),
  }));
  kept.readings = {
    'https://blog.example.org/best-booking-apps': reading({ competitorsLinked: ['rival.example'], competitorsMentioned: ['rival.example', 'bookfast.example'] }),
    'https://guides.example.net/salon-software': reading({ mentionsProduct: true, competitorsLinked: ['bookfast.example'] }),
    'http://old.example.net/booking-tools': reading({ state: 'unreadable' }),
  };
  const run = nextId();
  const read: ProspectReading = { ...reading({ competitorsLinked: ['rival.example'] }), language: 'en' };
  const cited: ProspectReason = { kind: 'cited', detail: 'Answers cite it for 4 buyer questions', runId: run, observation: 0 };
  const leaves: ProspectReason = { kind: 'leaves-you-out', detail: 'Names rival.example and bookfast.example, not you', runId: null, observation: null };
  const gap: ProspectReason = { kind: 'link-gap', detail: 'Links to rival.example (14), not to you', runId: run, observation: 0 };
  const ranking: ProspectReason = { kind: 'ranking-list', detail: 'Ranks 3 for "salon booking software"', runId: run, observation: 0 };
  const imported: ProspectReason = { kind: 'imported', detail: 'A newsletter list', runId: null, observation: null };
  kept.prospects = [
    newProspect('https://blog.example.org/best-booking-apps', [cited, leaves], { title: 'The 12 best booking apps for salons', reading: read }),
    newProspect('https://lists.example.net/salon-tools', [ranking, gap], { title: 'Salon tools worth paying for' }),
    newProspect('https://salon-weekly.example/', [gap], { site: true }),
    newProspect('https://old.example.net/roundup', [imported], { reading: { ...reading({ state: 'gone' }), language: null } }),
    newProspect('https://guides.example.net/salon-software', [cited], { title: 'Salon software: a buying guide', state: 'shortlisted', reading: read }),
    newProspect('https://coupons.example.org/booking', [ranking], { state: 'skipped', skipReason: 'Only lists coupons' }),
  ];
  kept.targeting = { revision: 1, skipReasons: ['link-gap'], languages: ['en'], blockedDomains: ['coupons.example.org'] };
  return state;
}

/** The project in use with pitches in every state. */
export function withSentPitches(state: MentionsState, id: string): MentionsState {
  const kept = withMentions(state, id)[id];
  const read: ProspectReading = { ...reading({}), language: 'en' };
  const reason: ProspectReason = { kind: 'imported', detail: 'A newsletter list', runId: null, observation: null };
  if (kept) withPitches(kept, (address, title) => newProspect(address, [reason], { title, state: 'shortlisted', reading: read }));
  return state;
}

/** More pages and prospects than one page of a list shows. */
export function withManyMentions(state: MentionsState, id: string): MentionsState {
  const kept = state[id];
  if (!kept) return state;
  const urls = Array.from({ length: 45 }, (_page, place) => `https://site-${place + 1}.example.org/list`);
  const prompts = Array.from({ length: 8 }, (_prompt, place) => `Which booking app suits salon number ${place + 1}?`);
  kept.answers = prompts.map((prompt, place) => ({
    prompt,
    engine: 'Recorded engine',
    citations: place === 0 ? urls : urls.slice(0, 1),
    at: now,
    runId: nextId(),
  }));
  findProspects(kept);
  return state;
}
