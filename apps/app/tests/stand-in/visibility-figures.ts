// SPDX-License-Identifier: Apache-2.0
// The figures of answer-engine visibility: a made-up brand and five competitors, each with a share of answers per
// engine that moves slowly from day to day. The filters count the prompts they leave in, so a narrow filter stands on
// few answers, and the rules follow the server: every engine weighs the same, a change is called one only when it is
// larger than chance explains, and a trend shows the brand with the four companies closest to it. Made-up data, the
// same on every run.
import type { BrandView, BreakdownRowView, BreakdownView, By, ChannelsView, ChannelView, CitedDomainView, CommunitiesView, CommunityView, CompanyFiguresView, CompanyView, DomainKindInput, EngineToneView, ExtraListView, ExtraRowView, ExtrasView, FigureOverTime, FlowView, FoundCompaniesView, FoundCompanyView, GapsView, Measure, MovedSourcesView, OverviewView, PageReadingView, PagesToAskView, PageToAskView, PartView, PromptStabilityView, PromptView, QuoteView, SearchesView, SourceChangesView, SourceKindView, SourcesView, StabilityView, ToneSplitView, ToneView, TrendView } from '@ever-pinler/runtime-api-client/api';

interface Company {
  id: string;
  name: string;
  /** Its share of answers on the model and on the app now, and what the brand gained since the period before. */
  model: number;
  app: number;
  gained: number;
  place: number;
  tone: number;
}

const companies: readonly Company[] = [
  { id: '7e551000-0000-4000-8000-000000000001', name: 'Harbor Cafe', model: 0.62, app: 0.48, gained: 0.07, place: 1.8, tone: 74 },
  { id: '7e551000-0000-4000-8000-000000000002', name: 'Tide Kitchen', model: 0.66, app: 0.57, gained: -0.01, place: 1.7, tone: 69 },
  { id: '7e551000-0000-4000-8000-000000000003', name: 'Pier Nine Coffee', model: 0.44, app: 0.41, gained: 0.01, place: 2.4, tone: 71 },
  { id: '7e551000-0000-4000-8000-000000000004', name: 'Old Port Bakery', model: 0.35, app: 0.38, gained: 0.0, place: 2.9, tone: 80 },
  { id: '7e551000-0000-4000-8000-000000000005', name: 'Casco Grill', model: 0.21, app: 0.29, gained: -0.02, place: 3.3, tone: 55 },
  { id: '7e551000-0000-4000-8000-000000000006', name: 'Ferry Lane Diner', model: 0.06, app: 0.04, gained: 0.0, place: 4.2, tone: 50 },
];
const engines = [
  { id: '7e552000-0000-4000-8000-000000000001', plugin: 'ever.answer.made-up', route: 'made-up-model', share: 'model', aDay: 3 },
  { id: '7e552000-0000-4000-8000-000000000002', plugin: 'ever.answer.made-up', route: 'made-up-app', share: 'app', aDay: 1 },
] as const;
type Engine = (typeof engines)[number];

const day = 86_400_000;
const mostDays = 731;
/** A chart over more days has a point a week. */
const daily = 90;

type Answer = { status: number; value: unknown };

interface Asked {
  days: number;
  to: number;
  engines: readonly Engine[];
  prompts: readonly PromptView[];
}

const dayOf = (time: number) => new Date(time).toISOString().slice(0, 10);
const listOf = (value: string | null) => (value ?? '').split(',').filter(Boolean);

function read(query: URLSearchParams, prompts: readonly PromptView[], now: number): Asked | undefined {
  const last = query.get('to');
  const to = last ? Date.parse(last) + (now % day) : now;
  const from = query.get('from');
  const days = from ? Math.round((to - (now % day) - Date.parse(from)) / day) + 1 : Number(query.get('days') ?? 30);
  if (!Number.isInteger(days) || days < 1 || days > mostDays) return undefined;
  const routes = listOf(query.get('engines'));
  const countries = listOf(query.get('countries'));
  const tags = listOf(query.get('tags'));
  const intents = listOf(query.get('intents'));
  const branded = query.get('branded');
  const ids = listOf(query.get('prompts'));
  const personas = listOf(query.get('personas'));
  const kept = prompts.filter(
    (prompt) =>
      prompt.asked &&
      (countries.length === 0 || countries.includes(prompt.country)) &&
      (tags.length === 0 || prompt.tags.some((tag) => tags.includes(tag))) &&
      (intents.length === 0 || intents.includes(prompt.intent ?? '')) &&
      (ids.length === 0 || ids.includes(prompt.id) || ids.includes(prompt.parentId ?? '')) &&
      (personas.length === 0 || personas.includes(prompt.personaId ?? '')) &&
      (branded === null || String(prompt.branded) === branded),
  );
  return { days, to, engines: engines.filter((engine) => routes.length === 0 || routes.includes(engine.route)), prompts: kept };
}

const answersOf = (asked: Asked, engine: Engine) => asked.prompts.length * engine.aDay * asked.days;
const clip = (value: number) => Math.min(1, Math.max(0, value));

/** A figure with its interval and its change, from its value, its value before, and the spread of one answer. */
function figure(value: number, before: number, spread: number, answers: number, pairs: number, most: number): FigureOverTime | null {
  if (answers === 0) return null;
  const error = spread / Math.sqrt(answers);
  const few = answers < 30 || pairs < 3;
  const least = most === Number.POSITIVE_INFINITY ? 1 : 0;
  return {
    value,
    low: Math.max(least, value - 1.96 * error),
    high: Math.min(most, value + 1.96 * error),
    answers,
    pairs,
    few,
    before,
    changed: !few && Math.abs(value - before) > 1.96 * error * Math.SQRT2,
  };
}

const share = (company: Company, engine: Engine) => company[engine.share];

function visibilityOf(company: Company, asked: Asked, only: readonly Engine[]) {
  const answers = only.reduce((total, engine) => total + answersOf(asked, engine), 0);
  const value = only.reduce((total, engine) => total + share(company, engine), 0) / Math.max(1, only.length);
  return figure(value, clip(value - company.gained), Math.sqrt(value * (1 - value)), answers, asked.prompts.length * only.length, 1);
}

function figuresOf(company: Company, asked: Asked): CompanyFiguresView {
  const visibility = visibilityOf(company, asked, asked.engines);
  const answers = visibility?.answers ?? 0;
  const pairs = visibility?.pairs ?? 0;
  const mean = (one: Company) => asked.engines.reduce((total, engine) => total + share(one, engine), 0);
  const all = companies.reduce((total, one) => total + mean(one), 0);
  const allBefore = companies.reduce((total, one) => total + mean(one) - one.gained * asked.engines.length, 0);
  const voice = all > 0 ? mean(company) / all : 0;
  const voiceBefore = allBefore > 0 ? (mean(company) - company.gained * asked.engines.length) / allBefore : 0;
  const mentions = Math.round(asked.engines.reduce((total, engine) => total + share(company, engine) * answersOf(asked, engine), 0));
  const first = clip(1.1 - company.place / 3);
  return {
    id: company.id,
    name: company.name,
    own: company === companies[0],
    visibility,
    shareOfVoice: figure(voice, voiceBefore, Math.sqrt(voice * (1 - voice)), answers, pairs, 1),
    shareOfRecommendations: figure(voice * 0.9, voiceBefore * 0.9, Math.sqrt(voice * (1 - voice)), answers, pairs, 1),
    position: figure(company.place, company.place + company.gained * 5, 0.9, mentions, pairs, Number.POSITIVE_INFINITY),
    firstPlace: figure(first, first, Math.sqrt(first * (1 - first)), mentions, pairs, 1),
    tone: figure(company.tone, company.tone + (company === companies[0] ? 6 : 0), 32, mentions, pairs, 100),
    mentions,
    byEngine: asked.engines.map((engine) => visibilityOf(company, asked, [engine])),
  };
}

function periodOf(asked: Asked, to: number) {
  const answered = asked.engines.reduce((total, engine) => total + answersOf(asked, engine), 0);
  const planned = Math.round(answered * 1.03);
  const branded = asked.prompts.filter((prompt) => prompt.branded).length;
  return {
    from: dayOf(to - (asked.days - 1) * day),
    to: dayOf(to),
    planned,
    answered,
    coverage: planned > 0 ? answered / planned : null,
    brandedShare: asked.prompts.length > 0 ? branded / asked.prompts.length : null,
    // The last week still waits for one of its days.
    waitingDays: asked.days === 7 ? 1 : 0,
  };
}

const badDays: Answer = { status: 422, value: { status: 422, code: 'invalid_period', message: 'Give the first and the last day as YYYY-MM-DD, the first not after the last, at most two years apart.' } };

/** The four figures of the brand, the parts of its change, and the same figures of every company. */
export function overviewOf(prompts: readonly PromptView[], query: URLSearchParams, now: number): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const period = periodOf(asked, asked.to);
  const listed = asked.prompts.length > 0 ? asked.engines.map((engine) => ({ id: engine.id, plugin: engine.plugin, route: engine.route, answers: answersOf(asked, engine) })) : [];
  const [own, ...others] = companies.map((company) => figuresOf(company, asked));
  const sorted = others.toSorted((one, other) => (other.visibility?.value ?? 0) - (one.visibility?.value ?? 0));
  const split = (figure: FigureOverTime | null | undefined) => {
    if (!figure) return null;
    const moved = figure.value - (figure.before ?? 0);
    return { same: moved * 0.75, engines: 0, prompts: moved * 0.35, others: moved * -0.1 };
  };
  const value: OverviewView = {
    period,
    before: periodOf(asked, asked.to - asked.days * day),
    companies: prompts.length > 0 && own ? [own, ...sorted] : [],
    engines: listed,
    changeParts: prompts.length > 0 && own ? { visibility: split(own.visibility), shareOfVoice: split(own.shareOfVoice), position: split(own.position), tone: split(own.tone) } : null,
  };
  return { status: 200, value };
}

const measures: readonly Measure[] = ['visibility', 'shareOfVoice', 'position', 'tone'];

/** A slow wave with small steps, so the lines look measured and stay the same on every run. */
const wave = (place: number, company: number) => Math.sin(place / 5 + company * 1.7) * 0.6 + Math.sin(place * 1.9 + company) * 0.4;

/** One measure of the brand and the four companies closest to it, a point a day, or a week over more than 90 days. */
export function trendOf(prompts: readonly PromptView[], query: URLSearchParams, now: number): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const measure = measures.find((one) => one === query.get('measure')) ?? 'visibility';
  const step = asked.days > daily ? 'week' : 'day';
  const first = asked.to - (asked.days - 1) * day;
  const monday = first - ((new Date(first).getUTCDay() + 6) % 7) * day;
  const starts: number[] = [];
  for (let at = step === 'week' ? monday : first; at <= asked.to; at += step === 'week' ? 7 * day : day) starts.push(at);
  const answered = asked.engines.reduce((total, engine) => total + answersOf(asked, engine), 0);
  const read1 = (one: CompanyFiguresView) => one[measure]?.value;
  const [own, ...others] = companies.map((company) => figuresOf(company, asked));
  const near = (one: CompanyFiguresView) => Math.abs((read1(one) ?? 99) - ((own && read1(own)) ?? 0));
  const shown = own ? [own, ...others.toSorted((one, other) => near(one) - near(other)).slice(0, 4)] : [];
  const reach = { visibility: 0.06, shareOfVoice: 0.02, position: 0.25, tone: 5 }[measure];
  const last = starts.length - 1;
  const value: TrendView = {
    measure,
    step,
    // The app missed one day, so its prompts keep the answers of the day before.
    points: starts.map((at, place) => ({ day: dayOf(at), answers: Math.round(answered / starts.length), keptPairs: step === 'day' && place === last - 4 && asked.engines.length > 1 ? asked.prompts.length : 0, changed: step === 'day' && place === last - 9 ? ['names'] : [] })),
    companies: (prompts.length > 0 ? shown : []).map((company) => {
      const place = companies.findIndex((one) => one.id === company.id);
      const now1 = read1(company) ?? 0;
      const before = company[measure]?.before ?? now1;
      const values = starts.map((_, at) => (answered === 0 ? null : now1 - ((now1 - before) * (last - at)) / Math.max(1, last) + wave(at, place) * reach));
      return { id: company.id, name: company.name, own: company.own, values: values.map((one) => (one === null ? null : Math.max(measure === 'position' ? 1 : 0, one))) };
    }),
  };
  return { status: 200, value };
}

const rowsOf: Record<By, (prompt: PromptView) => readonly string[]> = {
  prompt: (prompt) => [prompt.id],
  tag: (prompt) => prompt.tags,
  persona: (prompt) => (prompt.personaId ? [prompt.personaId] : []),
  intent: (prompt) => (prompt.intent ? [prompt.intent] : []),
  country: (prompt) => [prompt.country],
  engine: () => [],
};

/**
 * The brand's figures for each prompt, tag, persona, intent, market or engine. Each row leans its own way, so the rows
 * differ. The newest prompt has answers nobody has read yet, so its row has no figures.
 */
export function breakdownOf(prompts: readonly PromptView[], query: URLSearchParams, now: number): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const by = (Object.keys(rowsOf) as By[]).find((one) => one === query.get('by')) ?? 'prompt';
  const trend = trendOf(prompts, query, now).value as TrendView;
  const own = trend.companies[0]?.values ?? [];
  const newest = by === 'prompt' ? prompts.findLast((prompt) => prompt.asked)?.id : undefined;
  const keys = by === 'engine' ? asked.engines.map((engine) => engine.route) : [...new Set(asked.prompts.flatMap((prompt) => rowsOf[by](prompt)))];
  const rows = keys.map((key, place): BreakdownRowView => {
    const kept = by === 'engine' ? asked.prompts : asked.prompts.filter((prompt) => rowsOf[by](prompt).includes(key));
    const only: Asked = { ...asked, prompts: kept, engines: by === 'engine' ? asked.engines.filter((engine) => engine.route === key) : asked.engines };
    const lean = by === 'engine' ? 0 : Math.sin(place * 2.3) * 0.3;
    const brand = companies[0];
    if (!brand) throw new Error('The stand-in has a brand.');
    const figures = figuresOf({ ...brand, model: clip(brand.model + lean), app: clip(brand.app + lean), gained: brand.gained + lean / 3 }, only);
    return {
      key,
      name: by === 'prompt' ? (kept[0]?.text ?? key) : key,
      prompts: kept.length,
      answers: only.engines.reduce((total, engine) => total + answersOf(only, engine), 0),
      visibility: key === newest ? null : figures.visibility,
      shareOfVoice: key === newest ? null : figures.shareOfVoice,
      position: key === newest ? null : figures.position,
      tone: key === newest ? null : figures.tone,
      values: own.map((value) => (value === null || key === newest ? null : clip(value + lean))),
    };
  });
  const value: BreakdownView = { by, points: trend.points.map((point) => point.day), rows: rows.toSorted((one, other) => (other.visibility?.value ?? -1) - (one.visibility?.value ?? -1)) };
  return { status: 200, value };
}

/** The domains the made-up answers cite, with their share of all citations, their place, and what they gained. */
const cited = [
  { domain: 'guides.example.com', kind: 'other', share: 0.24, place: 1.6, gained: 0.02, pages: ['Breakfast in Portland, place by place', 'Where to eat by the water'] },
  { domain: 'reviews.example.com', kind: 'directory', share: 0.19, place: 2.1, gained: -0.01, pages: ['Cafes near the ferry'] },
  { domain: 'harbor-cafe.example.com', kind: 'other', share: 0.12, place: 2.4, gained: 0.03, pages: ['Our menu', 'Opening hours'] },
  { domain: 'tide-kitchen.example.com', kind: 'other', share: 0.09, place: 2.9, gained: 0.0, pages: ['Weekend brunch'] },
  { domain: 'maps.example.com', kind: 'other', share: 0.08, place: 3.3, gained: 0.01, pages: ['Harbor district'] },
] as const;
const brandOf = companies[0]?.id ?? '';

const companyView = (one: Company, kind: string, domains: string[]): CompanyView => ({ id: one.id, kind, name: one.name, otherNames: [], description: null, domains: domains.map((domain) => ({ domain, kind: 'site' })), mergedInto: null });

/** The brand and the competitors Harbor Cafe tracks from the start. */
export function firstCompanies(): { brand: BrandView; competitors: CompanyView[] } {
  const [brand, ...others] = companies;
  if (!brand) throw new Error('The stand-in has a brand.');
  const host = 'harbor-cafe.example.com';
  return {
    brand: { website: host, judgeMode: 'model', judgePlugin: null, judgeModel: null, revision: 1, paused: false, company: companyView(brand, 'brand', [host]) },
    competitors: others.map((one) => companyView(one, 'competitor', [`${one.name.toLowerCase().replaceAll(' ', '-')}.example.com`])),
  };
}

/** Whose domain each one is; the brand's own site is the brand's from the start. */
export const firstOwners = (): Record<string, string | null> => ({ 'harbor-cafe.example.com': brandOf, 'tide-kitchen.example.com': companies[1]?.id ?? null });

/** What the answers cite, and how much of it is the brand's own. The answers up to the day `gone` are no longer kept. */
export function sourcesOf(prompts: readonly PromptView[], query: URLSearchParams, now: number, owners: Record<string, string | null>, kinds: Record<string, string>, gone = ''): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const answered = asked.engines.reduce((total, engine) => total + answersOf(asked, engine), 0);
  const all = answered * 2;
  const rows = cited.map((one): CitedDomainView => {
    const company = companies.find((some) => some.id === owners[one.domain]);
    const citations = Math.round(all * one.share);
    const ofOwner = company && (company.id === brandOf ? 'own' : 'competitor');
    return { domain: one.domain, companyId: company?.id ?? null, company: company?.name ?? null, own: company?.id === brandOf, kind: kinds[one.domain] ?? ofOwner ?? one.kind, kindSet: one.domain in kinds, citations, share: one.share, answers: citations, prompts: Math.max(1, Math.round(asked.prompts.length * one.share * 2)), place: one.place, before: Math.round(all * (one.share - one.gained)) };
  });
  const own = rows.filter((row) => row.own);
  const sum = (of: (row: CitedDomainView) => number) => own.reduce((total, row) => total + of(row), 0);
  const part = (value: number, whole: number, before: number): PartView | null => (whole > 0 ? { value: value / whole, part: value, whole, before: before / whole } : null);
  const ofKind = (kind: string): SourceKindView => {
    const domains = rows.filter((row) => row.kind === kind);
    const total = (of: (row: CitedDomainView) => number) => domains.reduce((some, row) => some + of(row), 0);
    return { kind, domains: domains.length, citations: total((row) => row.citations), share: total((row) => row.share), before: total((row) => row.before) };
  };
  const wanted = query.get('kind');
  const listed = answered > 0 ? rows.filter((row) => !wanted || row.kind === wanted) : [];
  const value: SourcesView = {
    citations: all,
    ownShare: part(sum((row) => row.citations), all, sum((row) => row.before)),
    citedAnswers: dayOf(asked.to) <= gone ? null : part(Math.min(answered, sum((row) => row.answers)), answered, Math.min(answered, sum((row) => row.before))),
    kinds: answered > 0 ? [...new Set(rows.map((row) => row.kind))].map(ofKind).sort((one, other) => other.citations - one.citations) : [],
    allDomains: listed.length,
    domains: listed,
    owners: companies.map((company) => ({ id: company.id, name: company.name, own: company.id === brandOf })),
  };
  return { status: 200, value };
}

/** What the made-up model searched for; the app of the stand-in hides its searches. */
export function searchesOf(prompts: readonly PromptView[], query: URLSearchParams, now: number): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const engines = asked.engines.map((engine) => {
    const answers = answersOf(asked, engine);
    const shows = engine.route === 'made-up-model';
    return { plugin: engine.plugin, route: engine.route, answers, shown: shows ? answers : 0, hidden: shows ? 0 : answers, notOffered: 0 };
  });
  const shown = engines.reduce((total, engine) => total + engine.shown, 0);
  const phrases = shown === 0 ? [] : searched.map((one) => {
    const answers = Math.round(shown * one.share);
    const namingBrand = Math.round(answers * one.brand);
    return { phrase: one.phrase, answers, prompts: Math.max(1, Math.round(asked.prompts.length * one.share)), read: answers, namingBrand, brandRate: answers > 0 ? namingBrand / answers : null };
  });
  const words = (list: readonly string[]) => (shown === 0 ? [] : list.map((word, at) => ({ word, prompts: Math.max(1, 5 - at) })));
  const value: SearchesView = { engines: engines.filter((engine) => engine.answers > 0), allPhrases: phrases.length, phrases, added: words(['2026', 'reviews', 'portland', 'menu']), leftOut: words(['quiet', 'weekday', 'forty']) };
  return { status: 200, value };
}

/** Two companies the made-up answers name, until the project tracks them. */
export function foundIn(tracked: readonly { name: string }[]): Answer {
  const named: FoundCompanyView[] = [
    { name: 'Dockside Bakery', site: 'dockside-bakery.example.com', answers: 214, prompts: 6, answerId: 'answer-1' },
    { name: 'Fern & Fig', site: 'fernfig.example.com', answers: 38, prompts: 2, answerId: 'answer-2' },
  ];
  const value: FoundCompaniesView = { read: 990, companies: named.filter((one) => tracked.every((company) => company.name !== one.name)) };
  return { status: 200, value };
}

/** The product cards and the ads in the made-up answers. Only the app shows them. */
export function extrasOf(prompts: readonly PromptView[], query: URLSearchParams, now: number): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const shows = asked.engines.some((engine) => engine.route === 'made-up-app') && asked.prompts.length > 0;
  const of = (count: number) => asked.prompts.slice(0, count).map((prompt, at) => ({ id: prompt.id, text: prompt.text, answers: 9 - at * 2 }));
  const row = (title: string, site: string, company: string | null, price: string | null, all: number): ExtraRowView => ({ title, site, company, own: company === companies[0]?.name, price, answers: 6 * all, allPrompts: all, prompts: of(Math.min(all, 3)) });
  const list = (rows: ExtraRowView[]): ExtraListView => ({ all: shows ? rows.length : 0, rows: shows ? rows : [], latestOnly: false });
  const value: ExtrasView = {
    products: list([row('Harbor Cafe breakfast box for six', 'harbor-cafe.example.com', 'Harbor Cafe', '54 US dollars', 5), row('Tide Kitchen brunch voucher', 'tide-kitchen.example.com', 'Tide Kitchen', '40 US dollars', 2)]),
    sponsored: list([row('Book a table by the water', 'tables.example.com', null, null, 4)]),
  };
  return { status: 200, value };
}

/** The phrases of the made-up searches: the share of answers behind each, and how many of those name the brand. */
const searched = [
  { phrase: 'best breakfast portland 2026', share: 0.41, brand: 0.72 },
  { phrase: 'cafes near portland harbor reviews', share: 0.33, brand: 0.64 },
  { phrase: 'office breakfast catering portland menu', share: 0.17, brand: 0.38 },
  { phrase: 'clam chowder maine', share: 0.09, brand: 0.12 },
] as const;

/** The prompts whose made-up answers cite a competitor and never the brand: every third one, once a competitor has a domain. */
export function gapsOf(prompts: readonly PromptView[], query: URLSearchParams, now: number, owners: Record<string, string | null>): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const theirs = cited.filter((one) => owners[one.domain] && owners[one.domain] !== brandOf);
  const name = (domain: string) => companies.find((company) => company.id === owners[domain]);
  const gaps = asked.prompts
    .filter((_, at) => theirs.length > 0 && at % 3 === 0)
    .map((prompt, at) => {
      const domains = theirs.map((one, place) => ({ domain: one.domain, company: name(one.domain), citations: 24 - at * 4 - place * 3 }));
      return {
        promptId: prompt.id,
        prompt: prompt.text,
        citations: domains.reduce((sum, one) => sum + one.citations, 0),
        companies: domains.flatMap((one) => (one.company ? [{ id: one.company.id, name: one.company.name, citations: one.citations }] : [])),
        domains: domains.map((one) => one.domain),
      };
    });
  const value: GapsView = { all: gaps.length, gaps, next: null, competitorsHaveDomains: theirs.length > 0 };
  return { status: 200, value };
}

/** The pages of other sites that answers cite beside a competitor. */
export function toAskOf(prompts: readonly PromptView[], now: number, owners: Record<string, string | null>): Answer {
  const row = (url: string, at: number, passage: string | null, competitors: string[], count: number): PageToAskView => ({
    url,
    domain: new URL(url).hostname,
    prompts: count,
    answerId: `7e551000-0000-4000-8000-0000000a5c0${at}`,
    promptId: prompts[at]?.id ?? '',
    prompt: prompts[at]?.text ?? '',
    passage,
    competitors,
    citedAt: new Date(now - at * 86_400_000).toISOString(),
  });
  const pages = [
    row('https://guides.example.com/where-to-eat-by-the-water', 1, 'Tide Kitchen is the place most guides send a group to, with tables by the water and a set brunch.', ['Tide Kitchen', 'Pier Nine'], 3),
    row('https://reviews.example.com/cafes-near-the-ferry', 2, null, ['Tide Kitchen'], 1),
  ].filter((page) => prompts.length > 2 && !owners[page.domain]);
  return { status: 200, value: { all: pages.length, pages } satisfies PagesToAskView };
}

/** What only one of the two made-up periods cites. Pages are left out once answers up to the day `gone` left. */
export function sourceChangesOf(prompts: readonly PromptView[], query: URLSearchParams, now: number, gone = ''): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const compared = asked.engines.reduce((total, engine) => total + answersOf(asked, engine), 0) > 0;
  const pagesCompared = compared && dayOf(asked.to - (asked.days * 2 - 1) * day) > gone;
  const side = (domain: string, title: string, citations: number): MovedSourcesView => {
    const pages = pagesCompared ? [{ url: `https://${domain}/${title.toLowerCase().replaceAll(' ', '-')}`, title, citations, prompts: 4 }] : [];
    const domains = compared ? [{ domain, company: null, own: false, citations, prompts: 4 }] : [];
    return { allDomains: domains.length, domains, allPages: pages.length, pages };
  };
  const value: SourceChangesView = { compared, pagesCompared, new: side('local-eats.example.com', 'Where locals have breakfast', 18), dropped: side('old-port-guide.example.com', 'Ten places by the harbor', 11) };
  return { status: 200, value };
}

/** How settled the sources of the made-up prompts are: every prompt has its own share that stays. */
export function stabilityOf(prompts: readonly PromptView[], query: URLSearchParams, now: number): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const rows = asked.prompts.map((prompt, at): PromptStabilityView => {
    const stability = 22 + ((at * 17) % 71);
    return { promptId: prompt.id, prompt: prompt.text, stability, label: stability < 40 ? 'open' : stability < 70 ? 'contested' : 'settled', compared: at === 1 ? 2 : 14, few: at === 1 };
  });
  const value: StabilityView = { all: rows.length, prompts: rows.toSorted((one, other) => Number(one.few) - Number(other.few) || one.stability - other.stability) };
  return { status: 200, value };
}

/** The pages of one domain in the made-up answers. */
const readings: Record<string, (PageReadingView | null)[]> = {
  'guides.example.com': [
    { state: 'read', readAt: '2026-11-18T01:05:00.000Z', publishedAt: '2026-09-03T00:00:00.000Z', author: 'Nora Pike' },
    { state: 'gone', readAt: '2026-11-19T01:05:00.000Z', publishedAt: null, author: null },
  ],
  'reviews.example.com': [{ state: 'failed', readAt: '2026-11-18T01:06:00.000Z', publishedAt: null, author: null }],
};
export function citedPagesOf(domain: string): Answer {
  const pages = cited.find((one) => one.domain === domain)?.pages ?? [];
  return { status: 200, value: { pages: pages.map((title, at) => ({ url: `https://${domain}/${title.toLowerCase().replaceAll(/[^a-z]+/g, '-')}`, title, citations: 60 - at * 22, prompts: 4 - at, reading: readings[domain]?.[at] ?? null })) } };
}

/** Marks a domain for a company, or for nobody. The brand's own site stays its own. */
export function markDomain(owners: Record<string, string | null>, domain: string, company: string | null): Answer {
  if (domain === 'harbor-cafe.example.com' && company !== brandOf) return { status: 409, value: { status: 409, code: 'own_site', message: "The site of the brand stays its own. Change it in the brand's set-up." } };
  owners[domain] = company;
  return { status: 204, value: undefined };
}

/** The kinds of the made-up sources beside the companies: the more a kind is a company's own, the more answers name it. */
export function channelsOf(prompts: readonly PromptView[], query: URLSearchParams, now: number, owners: Record<string, string | null>, kinds: Record<string, string>): Answer {
  const sources = sourcesOf(prompts, query, now, owners, kinds);
  if (sources.status !== 200) return sources;
  const { citations, kinds: found, owners: tracked } = sources.value as SourcesView;
  const row = (kind: string | null, cited: number, at: number): ChannelView => ({ kind, citations: cited, share: citations > 0 ? cited / citations : 0, few: cited < 20, named: tracked.map((_, company) => Math.max(0.06, 0.64 - company * 0.22 + (at === 0 ? 0 : ((at + company) % 3) * 0.08 - 0.08))) });
  const value: ChannelsView = { companies: tracked, allCompetitors: tracked.length - 1, all: row(null, citations, 0), kinds: found.map((one, at) => row(one.kind, one.citations, at + 1)) };
  return { status: 200, value };
}

/** Where the two made-up engines go on a domain. */
export function flowOf(prompts: readonly PromptView[], query: URLSearchParams, now: number, domain: string): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const source = cited.find((one) => one.domain === domain);
  const engines = asked.engines.map((engine) => ({ plugin: engine.plugin, route: engine.route, citations: Math.round(answersOf(asked, engine) * 2 * (source?.share ?? 0)) })).filter((engine) => engine.citations > 0);
  const total = engines.reduce((sum, engine) => sum + engine.citations, 0);
  const part = (section: string, share: number, titles: readonly string[], all: number) => {
    const byEngine = engines.map((engine) => Math.round(engine.citations * share));
    return { section, citations: byEngine.reduce((sum, some) => sum + some, 0), byEngine, allPages: all, pages: titles.map((title) => ({ url: `https://${domain}${section === '/' ? '' : section}/${title.toLowerCase().replace(/[^a-z]+/g, '-')}`, title, citations: Math.round((total * share) / all) })) };
  };
  const value: FlowView = { citations: total, engines, sections: source && total > 0 ? [part('/portland', 0.7, source.pages, source.pages.length + 3), part('/', 0.3, source.pages.slice(0, 1), 1)] : [], mostCitedOnly: false };
  return { status: 200, value };
}

/** The communities the made-up answers cite, with their threads: 14 of 100 citations. */
export function communitiesOf(prompts: readonly PromptView[], query: URLSearchParams, now: number): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const total = asked.engines.reduce((sum, engine) => sum + answersOf(asked, engine) * 2, 0);
  const row = (site: string, name: string | null, share: number, titles: readonly string[], allThreads: number): CommunityView => {
    const citations = Math.round(total * share);
    const threads = titles.map((title, at) => ({ url: `https://${site}/${name ? `${name}/` : ''}comments/${at + 1}/${title.toLowerCase().replaceAll(/[^a-z]+/g, '-')}`, title, citations: Math.round(citations / (at + 2)), prompts: 3 - at }));
    return { site, name, citations, share: total > 0 ? citations / total : 0, allThreads, threads };
  };
  const rows = [
    row('talk.example.com', 'r/portland', 0.08, ['Best breakfast near the ferry?', 'Where do you work from a cafe'], 9),
    row('forum.example.org', 'food-and-drink', 0.04, ['Harbor Cafe or Tide Kitchen for a team lunch'], 1),
    row('forum.example.org', null, 0.02, [], 0),
  ].filter((one) => one.citations > 0);
  const citations = rows.reduce((sum, one) => sum + one.citations, 0);
  const value: CommunitiesView = { citations, share: total > 0 ? citations / total : 0, allCommunities: rows.length, mostCitedOnly: false, communities: rows };
  return { status: 200, value };
}

/** Names the kind of a domain, or goes back to the one its name gives. */
export function nameKind(kinds: Record<string, string>, domain: string, { kind }: DomainKindInput): Answer {
  if (kind && kind.length > 40) return { status: 422, value: { status: 422, code: 'invalid_kind', message: 'A kind has 1 to 40 characters.' } };
  if (kind) kinds[domain] = kind;
  else delete kinds[domain];
  return { status: 204, value: undefined };
}

/** How the answers speak of the brand, engine by engine, with passages to read. */
export function toneOf(prompts: readonly PromptView[], query: URLSearchParams, now: number, quotes: readonly QuoteView[]): Answer {
  const asked = read(query, prompts, now);
  if (!asked) return badDays;
  const brand = companies[0];
  if (!brand) throw new Error('The stand-in has a brand.');
  const splitOf = (answers: number): ToneSplitView => {
    const [positive, mixed, negative] = [0.58, 0.12, 0.08].map((share) => Math.round(answers * share)) as [number, number, number];
    return { positive, neutral: Math.max(0, answers - positive - mixed - negative), mixed, negative };
  };
  const engineViews = asked.engines
    .filter((engine) => answersOf(asked, engine) > 0)
    .map((engine): EngineToneView => {
      const figures = figuresOf(brand, { ...asked, engines: [engine] });
      return { plugin: engine.plugin, route: engine.route, tone: figures.tone, split: splitOf(figures.mentions) };
    });
  const sum = (tone: keyof ToneSplitView) => engineViews.reduce((total, engine) => total + engine.split[tone], 0);
  const value: ToneView = {
    tone: engineViews.length > 0 ? figuresOf(brand, asked).tone : null,
    split: { positive: sum('positive'), neutral: sum('neutral'), mixed: sum('mixed'), negative: sum('negative') },
    engines: engineViews,
    quotes: engineViews.length > 0 ? [...quotes] : [],
  };
  return { status: 200, value };
}
