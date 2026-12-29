// SPDX-License-Identifier: Apache-2.0
// The search figures of the stand-in: one project reads Search Console, the same made-up numbers on every run so that
// captures stay the same, with two days not read yet, a day cut at the row limit and days that may still change.
import type { Project } from '@ever-pinler/runtime-api-client';
import { answerSocial, createSocial } from './social.ts';
import type {
  IndexStateView,
  MeasuresView,
  OpportunityKindView,
  VisitMeasuresView,
  SearchMoversView,
  SearchPerformanceView,
  SearchPointView,
  SearchRowView,
  SiteDataConnectionView,
  SiteDataSourceView,
} from '@ever-pinler/runtime-api-client/api';

type Answer = { status: number; value: unknown };

/** What a test changed: connections, saved brand terms, how far each first import got, and the pages people asked about. */
export interface SiteDataState {
  social: ReturnType<typeof createSocial>;
  connections: Record<string, SiteDataConnectionView[]>;
  terms: Record<string, string[]>;
  imported: Record<string, number>;
  asked: Record<string, { page: string; reads: number; tomorrow: boolean }[]>;
}

const dayLength = 86_400_000;
/** Days a source has not read yet, a day it cut, and the first day it may still change. */
const notRead = new Set(['2026-12-18', '2026-12-19']);
const cutDay = '2026-12-02';
const freshFrom = '2026-12-15';
const firstImportDays = 480;

const google = 'ever.site-source.google-search';
const bing = 'ever.site-source.bing';
const plausible = 'ever.site-source.plausible';
const umami = 'ever.site-source.umami';

const timeOf = (day: string) => Date.parse(`${day}T00:00:00Z`);
const dayAt = (time: number) => new Date(time).toISOString().slice(0, 10);

/** A second Search Console account of the workspace, as an agency keeps one per client. */
const clientsAccount = '00000000-0000-4000-8000-00000000c11e';

/** How Search Console writes a property of a domain with every site below it. */
const wholeDomain = 'sc-domain:';

/** What a source gives: Search Console also the index, the analytics sources visits only. */
function givesOf(pluginId: string) {
  if (pluginId === google) return ['search', 'index'];
  if (pluginId === umami || pluginId === plausible) return ['visits'];
  return ['search'];
}

function connectionOf(project: Project, pluginId: string, property: string, state: string, accountId: string | null = null): SiteDataConnectionView {
  return {
    id: `${pluginId}-${project.id}`,
    pluginId,
    accountId,
    property,
    propertyLabel: property,
    scope: property.startsWith(wholeDomain) ? { kind: 'domain', value: property.slice(wholeDomain.length) } : { kind: 'prefix', value: project.domain },
    siteHost: project.domain,
    gives: givesOf(pluginId),
    engine: pluginId === bing ? 'bing' : 'google',
    state,
    connectedAt: '2026-08-19T09:00:00Z',
    updatedAt: '2026-12-20T06:00:00Z',
  };
}

export function createSiteData(projects: readonly Project[]): SiteDataState {
  const harbor = projects.find(({ id }) => id === 'harbor-cafe');
  const connections = harbor ? { [harbor.id]: [connectionOf(harbor, google, `sc-domain:${harbor.domain}`, 'ready'), connectionOf(harbor, umami, harbor.domain, 'ready')] } : {};
  return { connections, terms: {}, imported: {}, asked: {}, social: createSocial() };
}

function sourcesOf(state: SiteDataState, project: Project): SiteDataSourceView[] {
  const connected = (pluginId: string) => state.connections[project.id]?.find((one) => one.pluginId === pluginId) ?? null;
  return [
    { pluginId: bing, title: 'Bing Webmaster Tools', summary: 'Reads the search figures of your sites at Bing.', on: true, gives: ['search'], engine: 'bing', account: { state: 'works', label: 'Key of ines@example.com' }, moreAccounts: [], connection: connected(bing) },
    { pluginId: google, title: 'Google Search Console', summary: 'Reads the search figures and index states of your sites at Google.', on: true, gives: ['search', 'index'], engine: 'google', account: { state: 'works', label: 'ines@example.com' }, moreAccounts: [{ id: clientsAccount, label: 'clients@example.com' }], connection: connected(google) },
    { pluginId: umami, title: 'Umami', summary: 'Reads the visits of your sites at Umami, with the site each visit came from.', on: true, gives: ['visits'], account: { state: 'works', label: 'Key of ines@example.com' }, moreAccounts: [], connection: connected(umami) },
    { pluginId: plausible, title: 'Plausible', summary: 'Reads the visits of your sites at Plausible.', on: true, gives: ['visits'], account: { state: 'none' }, moreAccounts: [], connectLink: { kind: 'account_form', address: `/settings/plugins/${plausible}` }, connection: connected(plausible) },
  ];
}

/** Clicks and impressions of a day, the same for the same day; weekends are quieter. */
function dayMeasures(day: string): MeasuresView {
  const time = timeOf(day);
  const place = Math.round((time - Date.UTC(2025, 0, 1)) / dayLength);
  const weekend = [0, 6].includes(new Date(time).getUTCDay()) ? 0.7 : 1;
  const clicks = Math.round((120 + place * 0.12 + ((place * 37) % 23)) * weekend);
  const impressions = clicks * 31 + ((place * 53) % 400);
  return { clicks, impressions, ctr: clicks / impressions, position: Math.round((11.5 - place * 0.004) * 10) / 10 };
}

function sum(days: readonly string[]): MeasuresView {
  const read = days.filter((day) => !notRead.has(day));
  const measured = read.map(dayMeasures);
  const clicks = measured.reduce((total, one) => total + one.clicks, 0);
  const impressions = measured.reduce((total, one) => total + one.impressions, 0);
  const weighted = measured.reduce((total, one) => total + (one.position ?? 0) * one.impressions, 0);
  if (impressions === 0) return { clicks: 0, impressions: 0, ctr: null, position: null };
  return { clicks, impressions, ctr: clicks / impressions, position: Math.round((weighted / impressions) * 10) / 10 };
}

function daysBetween(from: string, to: string): string[] {
  const days: string[] = [];
  for (let time = timeOf(from); time <= timeOf(to); time += dayLength) days.push(dayAt(time));
  return days;
}

/** The first day of the point a day falls in. */
function pointOf(day: string, step: string) {
  if (step === 'month') return `${day.slice(0, 7)}-01`;
  if (step !== 'week') return day;
  const time = timeOf(day);
  const back = (new Date(time).getUTCDay() + 6) % 7;
  return dayAt(time - back * dayLength);
}

function changeOf(before: MeasuresView, after: MeasuresView) {
  const share = (one: number, two: number) => (one > 0 ? (two - one) / one : null);
  const both = (one?: number | null, two?: number | null) => (one === null || one === undefined || two === null || two === undefined ? null : two - one);
  return {
    clicks: after.clicks - before.clicks,
    clicksShare: share(before.clicks, after.clicks),
    impressions: after.impressions - before.impressions,
    impressionsShare: share(before.impressions, after.impressions),
    ctr: both(before.ctr, after.ctr),
    position: both(before.position, after.position),
  };
}

/** The queries of the site, each with its share of the clicks and of the impressions, and its position. */
const queries: readonly (readonly [string, number, number, number])[] = [
  ['harbor cafe', 0.21, 0.06, 1.2],
  ['harbor cafe menu', 0.12, 0.04, 1.6],
  ['oyster brunch near me', 0.09, 0.11, 6.4],
  ['best flat white harbor', 0.07, 0.08, 4.1],
  ['harborcafe opening hours', 0.06, 0.02, 1.1],
  ['seafood breakfast', 0.05, 0.12, 9.8],
  ['cold brew recipe', 0.04, 0.16, 14.2],
  ['pastry shop by the sea', 0.04, 0.05, 5.3],
  ['vegan brunch', 0.03, 0.09, 11.7],
  ['coffee roast levels', 0.03, 0.1, 17.9],
];
const pages = ['https://harbor-cafe.example.com/', 'https://harbor-cafe.example.com/menu', 'https://harbor-cafe.example.com/menu/brunch', 'https://harbor-cafe.example.com/blog/cold-brew'];
const devices = [['mobile', 0.64], ['desktop', 0.31], ['tablet', 0.05]] as const;

function rowsOf(group: string, totals: MeasuresView, days: readonly string[], terms: readonly string[]): (SearchRowView & { weight: number })[] {
  const share = (weight: number, impressionsWeight: number, position: number | null, key: string): SearchRowView & { weight: number } => {
    const clicks = Math.round(totals.clicks * weight);
    const impressions = Math.round(totals.impressions * impressionsWeight);
    return { key, clicks, impressions, ctr: impressions > 0 ? clicks / impressions : null, position, weight };
  };
  if (group === 'date') return days.map((day) => ({ key: day, ...dayMeasures(day), weight: 1 }));
  if (group === 'device') return devices.map(([device, weight]) => share(weight, weight, 10.4, device));
  if (group === 'page') return pages.map((page, place) => share(0.4 / (place + 1), 0.3 / (place + 1), 3 + place * 2.5, page));
  if (group === 'country') return [share(0.7, 0.66, 9.8, 'usa'), share(0.2, 0.22, 12.1, 'can'), share(0.1, 0.12, 14.3, 'gbr')];
  if (group === 'search_type') return [share(1, 1, totals.position ?? null, 'web')];
  const isBrand = (query: string) => terms.some((term) => query.includes(term) || query.replaceAll(' ', '').includes(term.replaceAll(' ', '')));
  return queries.map(([query, clicks, impressions, position]) => ({ ...share(clicks, impressions, position, query), brand: isBrand(query) }));
}

function matches(text: string, asked: string | null, how: string | null) {
  if (!asked) return true;
  if (how === 'is') return text === asked;
  if (how === 'not_contains') return !text.includes(asked);
  if (how === 'starts_with') return text.startsWith(asked);
  return text.includes(asked);
}

function sorted(rows: SearchRowView[], sort: string, order: string) {
  const valueOf = (row: SearchRowView) => (sort === 'clicks_change' ? (row.change?.clicks ?? 0) : (row[sort as keyof MeasuresView] ?? 0));
  const direction = order === 'asc' ? 1 : -1;
  return rows.toSorted((one, other) => direction * (valueOf(one) - valueOf(other)));
}

function performance(state: SiteDataState, project: Project, url: URL): SearchPerformanceView {
  const asked = (name: string) => url.searchParams.get(name);
  const to = asked('to') ?? '2026-12-17';
  const from = asked('from') ?? dayAt(timeOf(to) - 27 * dayLength);
  const days = daysBetween(from, to);
  const length = days.length * dayLength;
  const compare = asked('compare');
  const shift = compare === 'year' ? 364 * dayLength : compare === 'previous' ? length : 0;
  const before = (day: string) => dayAt(timeOf(day) - shift);
  const terms = state.terms[project.id] ?? ['harbor cafe'];
  const step = asked('points') ?? 'day';
  const points = [...new Set(days.map((day) => pointOf(day, step)))].map((key): SearchPointView => {
    const inside = days.filter((day) => pointOf(day, step) === key);
    const now = sum(inside);
    const then = shift > 0 ? sum(inside.map(before)) : null;
    const unread = inside.filter((day) => notRead.has(day)).length;
    return { key, ...now, before: then, change: then ? changeOf(then, now) : null, notRead: unread, cut: inside.includes(cutDay) ? 1 : 0, fresh: inside.filter((day) => day >= freshFrom && !notRead.has(day)).length };
  });
  const totalsNow = sum(days);
  const totalsBefore = shift > 0 ? sum(days.map(before)) : null;
  const group = asked('group') ?? 'query';
  const groupRows = rowsOf(group, totalsNow, days, terms).map(({ weight: _weight, ...row }) => ({
    ...row,
    before: totalsBefore ? { ...row, clicks: Math.round(row.clicks * 0.9) } : null,
    change: totalsBefore ? changeOf({ ...row, clicks: Math.round(row.clicks * 0.9) }, row) : null,
  }));
  const brand = asked('brand');
  const filtered = groupRows.filter((row) => {
    const isQuery = group === 'query';
    const brandFits = !brand || !isQuery || (brand === 'brand') === row.brand;
    return brandFits && (!isQuery || matches(row.key, asked('query'), asked('queryMatch'))) && (group !== 'page' || matches(row.key, asked('page'), asked('pageMatch')));
  });
  const ordered = sorted(filtered, asked('sort') ?? 'clicks', asked('order') ?? 'desc');
  const offset = Number(asked('offset') ?? 0);
  const limit = Number(asked('limit') ?? 100);
  const brandRows = rowsOf('query', totalsNow, days, terms);
  const clicksOf = (rows: readonly SearchRowView[]) => rows.reduce((total, row) => total + row.clicks, 0);
  const brandClicks = clicksOf(brandRows.filter((row) => row.brand));
  return {
    from,
    to,
    compareFrom: shift > 0 ? before(from) : null,
    compareTo: shift > 0 ? before(to) : null,
    sources: [google],
    totals: { key: 'total', ...totalsNow, before: totalsBefore, change: totalsBefore ? changeOf(totalsBefore, totalsNow) : null },
    points,
    rows: ordered.slice(offset, offset + limit),
    totalRows: ordered.length,
    days: { days: days.length, notRead: days.filter((day) => notRead.has(day)).length, cut: days.includes(cutDay) ? 1 : 0, fresh: days.filter((day) => day >= freshFrom && !notRead.has(day)).length },
    hiddenQueries: group === 'query' ? { clicks: totalsNow.clicks - clicksOf(brandRows), impressions: Math.round(totalsNow.impressions * 0.07), clicksShare: 1 - clicksOf(brandRows) / Math.max(1, totalsNow.clicks) } : null,
    brandSplit: brand ? null : { terms, brand: { clicks: brandClicks, impressions: 0 }, notBrand: { clicks: clicksOf(brandRows) - brandClicks, impressions: 0 } },
  };
}

const measures = (clicks: number, impressions: number, position: number): MeasuresView => ({ clicks, impressions, ctr: clicks / impressions, position });

const movers: Record<string, SearchMoversView> = {
  query: {
    from: '2026-11-20', to: '2026-12-17', compareFrom: '2026-10-23', compareTo: '2026-11-19', group: 'query',
    winners: [{ key: 'oyster brunch near me', before: measures(90, 2400, 8.1), after: measures(161, 2700, 6.4), clicksChange: 71, reason: 'position' }],
    losers: [{ key: 'cold brew recipe', before: measures(140, 5200, 9.9), after: measures(97, 5100, 14.2), clicksChange: -43, reason: 'other_page', topPage: pages[3], topPageBefore: pages[1] }],
    new: [{ key: 'pastry shop by the sea', before: measures(0, 10, 30), after: measures(18, 410, 5.3), clicksChange: 18, reason: 'new' }],
    lost: [{ key: 'harbor cafe gift card', before: measures(12, 90, 2.2), after: { clicks: 0, impressions: 0 }, clicksChange: -12, reason: 'lost' }],
  },
  page: {
    from: '2026-11-20', to: '2026-12-17', compareFrom: '2026-10-23', compareTo: '2026-11-19', group: 'page',
    winners: [{ key: pages[2] ?? '', before: measures(210, 6100, 7.4), after: measures(290, 8800, 6.9), clicksChange: 80, reason: 'demand' }],
    losers: [{ key: pages[3] ?? '', before: measures(180, 7000, 9.2), after: measures(120, 6900, 9.3), clicksChange: -60, reason: 'click_rate' }],
    new: [],
    lost: [],
  },
};

const advice: Record<string, string> = {
  almost_there: 'Improve the page that ranks for this query.',
  low_click_rate: 'Rewrite the title and the description.',
  two_pages: 'Keep the stronger page; merge or redirect the other.',
  losing_clicks: 'Refresh the page.',
  new_query: 'Add the query to a keyword list.',
  decaying: 'Refresh the page, or merge it into a stronger one.',
};

function kind(name: string, rows: OpportunityKindView['rows']): OpportunityKindView {
  return { kind: name, advice: advice[name] ?? '', total: rows.length, rows };
}

const blank = { pages: [], periods: [] };
const opportunities = {
  from: '2026-11-20',
  to: '2026-12-17',
  curve: 'starting',
  kinds: [
    kind('almost_there', [
      { ...blank, query: 'oyster brunch near me', page: pages[2], measures: measures(161, 2700, 6.4), gain: 109 },
      { ...blank, query: 'seafood breakfast', page: pages[2], measures: measures(88, 5300, 9.8), gain: 442 },
    ]),
    kind('low_click_rate', [{ ...blank, query: 'best flat white harbor', page: pages[1], measures: measures(40, 2900, 4.1), gain: 163 }]),
    kind('two_pages', [{ ...blank, query: 'cold brew recipe', measures: measures(97, 5100, 14.2), pages: [{ page: pages[3] ?? '', impressions: 3100 }, { page: pages[1] ?? '', impressions: 2000 }], switches: 9 }]),
    kind('losing_clicks', [{ ...blank, page: pages[3], measures: measures(120, 6900, 9.3), clicksBefore: 180, gain: 60 }]),
    kind('new_query', [{ ...blank, query: 'pastry shop by the sea', page: pages[0], measures: measures(18, 410, 5.3) }]),
    kind('decaying', [{ ...blank, page: pages[1], measures: measures(310, 9100, 4.4), periods: [480, 420, 360, 310] }]),
  ],
};

function properties(project: Project, accountId: string | null) {
  const covers = (domain: string) => ({ coversProject: domain === project.domain });
  if (accountId === clientsAccount) {
    const address = `https://${project.domain}/blog/`;
    const domain = `${wholeDomain}example.com`;
    return {
      properties: [
        { id: address, label: address, scope: { kind: 'prefix', value: address }, coversProject: true },
        { id: domain, label: domain, scope: { kind: 'domain', value: 'example.com' }, coversProject: true },
      ],
    };
  }
  return {
    properties: ['harbor-cafe.example.com', 'green-bikes.example.com'].map((domain) => ({
      id: `https://${domain}/`,
      label: `https://${domain}/`,
      scope: { kind: 'prefix', value: domain },
      ...covers(domain),
    })),
  };
}

/** The stored days of a connection, with the first import going 160 days further each time the page asks. */
function statusOf(state: SiteDataState, project: Project) {
  const connections = (state.connections[project.id] ?? []).map((connection) => {
    const key = `${project.id}|${connection.pluginId}`;
    const imported = state.imported[key];
    const running = imported !== undefined && imported < firstImportDays;
    if (imported !== undefined) state.imported[key] = Math.min(firstImportDays, imported + 160);
    if (!running && connection.state === 'first_import') connection.state = 'ready';
    const read = imported ?? 478;
    const done = { id: `import-${key}`, data: 'search', kind: 'first', state: running ? 'running' : 'done', from: '2025-08-19', to: '2026-12-17', daysDone: read, daysTotal: firstImportDays };
    const days = { data: connection.gives.includes('search') ? 'search' : 'visits', read, cut: imported === undefined ? 1 : 0, empty: 0, failed: 0, oldest: read > 0 ? dayAt(timeOf('2026-12-17') - (read - 1) * dayLength) : null, newest: read > 0 ? '2026-12-17' : null, import: running ? done : null };
    return { connection, days: [days] };
  });
  return { connections };
}

/** Visits of a day, the same for the same day; a cafe has more of them at the weekend. */
function dayVisits(day: string): VisitMeasuresView {
  if (notRead.has(day)) return { sessions: 0, users: 0, keyEvents: 0, revenue: null };
  const time = timeOf(day);
  const place = Math.round((time - Date.UTC(2025, 0, 1)) / dayLength);
  const weekend = [0, 6].includes(new Date(time).getUTCDay()) ? 1.3 : 1;
  const sessions = Math.round((410 + place * 0.2 + ((place * 29) % 37)) * weekend);
  return { sessions, users: Math.round(sessions * 0.82), keyEvents: Math.round(sessions * 0.031), revenue: null };
}

function visitsOf(days: readonly string[], share: number): VisitMeasuresView {
  const measured = days.map(dayVisits);
  const add = (pick: (one: VisitMeasuresView) => number | null | undefined) => Math.round(measured.reduce((total, one) => total + (pick(one) ?? 0), 0) * share);
  return { sessions: add((one) => one.sessions), users: add((one) => one.users), keyEvents: add((one) => one.keyEvents), revenue: null };
}

function visitChange(before: VisitMeasuresView, after: VisitMeasuresView) {
  const of = (one?: number | null, two?: number | null) => (one === null || one === undefined || two === null || two === undefined ? null : two - one);
  const share = (one?: number | null, two?: number | null) => (one ? ((two ?? 0) - one) / one : null);
  return {
    sessions: of(before.sessions, after.sessions),
    sessionsShare: share(before.sessions, after.sessions),
    users: of(before.users, after.users),
    usersShare: share(before.users, after.users),
    keyEvents: of(before.keyEvents, after.keyEvents),
    keyEventsShare: share(before.keyEvents, after.keyEvents),
  };
}

/** The channels of the site's visits, and the sources inside them, each with its share of the sessions. */
const visitSources: readonly (readonly [string, string, number])[] = [
  ['google', 'organic_search', 0.43],
  ['', 'direct', 0.21],
  ['localguide.example.com', 'referral', 0.11],
  ['instagram.com', 'social', 0.09],
  ['chatgpt.com', 'answer_engine', 0.045],
  ['perplexity.ai', 'answer_engine', 0.015],
  ['newsletter', 'email', 0.04],
  ['bing', 'organic_search', 0.03],
  ['ads', 'paid_search', 0.02],
  ['other.example.com', 'other', 0.01],
];
const landingShares = [0.38, 0.27, 0.21, 0.14];
const channels = ['organic_search', 'direct', 'referral', 'social', 'answer_engine', 'email', 'paid_search', 'other'];
/** Visits from answer engines: each engine's share of the sessions, and the pages they land on. */
const engineShares: readonly (readonly [string, number, readonly (readonly [number, number])[]])[] = [
  ['openai', 0.045, [[2, 0.5], [3, 0.3], [0, 0.2]]],
  ['perplexity', 0.015, [[1, 0.6], [0, 0.4]]],
];

/** The range a visits address asks for, and the days compared with. */
function visitRange(url: URL) {
  const asked = (name: string) => url.searchParams.get(name);
  const to = asked('to') ?? '2026-12-17';
  const from = asked('from') ?? dayAt(timeOf(to) - 27 * dayLength);
  const days = daysBetween(from, to);
  const compare = asked('compare');
  const shift = compare === 'year' ? 364 * dayLength : compare === 'previous' || compare === null ? days.length * dayLength : 0;
  const before = (day: string) => dayAt(timeOf(day) - shift);
  return { from, to, days, shift, before };
}

function visitRow(key: string, days: readonly string[], range: ReturnType<typeof visitRange>, share: number) {
  const now = visitsOf(days, share);
  const then = range.shift > 0 ? visitsOf(days.map(range.before), share * 0.92) : null;
  return { key, ...now, before: then, change: then ? visitChange(then, now) : null };
}

function visits(project: Project, url: URL) {
  const asked = (name: string) => url.searchParams.get(name);
  const range = visitRange(url);
  const channel = asked('channel');
  const source = asked('source');
  const kept = visitSources.filter(([name, of]) => (!channel || of === channel) && (!source || name.includes(source)));
  const sourceShare = kept.reduce((total, [, , share]) => total + share, 0);
  const site = `https://${project.domain}`;
  const landing = [`${site}/`, `${site}/menu`, `${site}/menu/brunch`, `${site}/blog/cold-brew`].map((page, place) => [page, landingShares[place] ?? 0] as const);
  const pagesKept = landing.filter(([page]) => matches(page, asked('page'), asked('pageMatch')));
  const share = sourceShare * pagesKept.reduce((total, [, part]) => total + part, 0);
  const step = asked('points') ?? 'day';
  const points = [...new Set(range.days.map((day) => pointOf(day, step)))].map((key) => {
    const inside = range.days.filter((day) => pointOf(day, step) === key);
    return { ...visitRow(key, inside, range, share), notRead: inside.filter((day) => notRead.has(day)).length, fresh: inside.filter((day) => day >= freshFrom && !notRead.has(day)).length };
  });
  const group = asked('group') ?? 'channel';
  const byChannel = channels.map((name) => [name, kept.filter(([, of]) => of === name).reduce((total, [, , part]) => total + part, 0)] as const).filter(([, part]) => part > 0);
  const byGroup: Record<string, readonly (readonly [string, number])[]> = {
    channel: byChannel,
    source: kept.map(([name, , part]) => [name, part] as const),
    page: pagesKept.map(([page, part]) => [page, part * sourceShare] as const),
  };
  const rows = group === 'date' ? range.days.map((day) => visitRow(day, [day], range, share)) : (byGroup[group] ?? []).map(([key, part]) => visitRow(key, range.days, range, part));
  const ordered = rows.toSorted((one, other) => (other.sessions ?? 0) - (one.sessions ?? 0));
  const offset = Number(asked('offset') ?? 0);
  const limit = Number(asked('limit') ?? 100);
  return {
    from: range.from,
    to: range.to,
    compareFrom: range.shift > 0 ? range.before(range.from) : null,
    compareTo: range.shift > 0 ? range.before(range.to) : null,
    sources: [umami],
    given: ['sessions', 'users', 'keyEvents'],
    totals: visitRow('total', range.days, range, share),
    points,
    rows: ordered.slice(offset, offset + limit),
    totalRows: ordered.length,
    days: { days: range.days.length, notRead: range.days.filter((day) => notRead.has(day)).length, cut: range.days.includes(cutDay) ? 1 : 0, fresh: range.days.filter((day) => day >= freshFrom && !notRead.has(day)).length },
  };
}

function answerEngineVisits(project: Project, url: URL) {
  const range = visitRange(url);
  const site = `https://${project.domain}`;
  const landing = [`${site}/`, `${site}/menu`, `${site}/menu/brunch`, `${site}/blog/cold-brew`];
  const engines = engineShares.map(([engine, share]) => visitRow(engine, range.days, range, share));
  const pages = engineShares.flatMap(([engine, share, parts]) => parts.map(([place, part]) => ({ engine, ...visitRow(landing[place] ?? site, range.days, range, share * part) })));
  const days = engineShares.flatMap(([engine, share]) => range.days.map((day) => ({ engine, day, ...visitsOf([day], share) })));
  const total = engineShares.reduce((sum, [, share]) => sum + share, 0);
  return {
    from: range.from,
    to: range.to,
    compareFrom: range.shift > 0 ? range.before(range.from) : null,
    compareTo: range.shift > 0 ? range.before(range.to) : null,
    sources: [umami],
    given: ['sessions', 'users', 'keyEvents'],
    canTell: true,
    message: null,
    totals: visitRow('total', range.days, range, total),
    engines,
    pages: pages.toSorted((one, other) => (other.sessions ?? 0) - (one.sessions ?? 0)),
    totalPages: pages.length,
    days,
  };
}

/** Search Console allows this many checks a day; the stand-in has one left, so a second page waits for tomorrow. */
const checksPerDay = 2000;
const checksUsed = 1999;
const reportOf = (page: string) => `https://search.google.com/search-console/inspect?resource_id=sc-domain%3Aharbor-cafe.example.com&id=${encodeURIComponent(page)}`;

function checkedRow(page: string, state: string, more: Partial<IndexStateView> = {}): IndexStateView {
  const done = state !== 'waiting';
  return {
    page,
    state,
    verdict: state === 'indexed' ? 'PASS' : null,
    coverage: state === 'indexed' ? 'Submitted and indexed' : null,
    lastCrawlAt: state === 'indexed' ? '2026-12-16T04:12:00Z' : null,
    checkedAt: done ? '2026-12-18T07:00:00Z' : null,
    reportLink: done ? reportOf(page) : null,
    reason: null,
    waitsUntil: null,
    askedBy: 'schedule',
    ...more,
  };
}

/** The checked pages of the site, then those a person asked about: waiting at the first read, in the index after it. */
function indexStates(state: SiteDataState, project: Project, url: URL) {
  const site = `https://${project.domain}`;
  const listed = [
    checkedRow(`${site}/`, 'indexed'),
    checkedRow(`${site}/menu`, 'indexed'),
    checkedRow(`${site}/menu/brunch`, 'not_indexed', { verdict: 'NEUTRAL', coverage: 'Crawled - currently not indexed', reason: 'The page left the index since its check before.' }),
    checkedRow(`${site}/blog/cold-brew`, 'failed', { reason: 'Search Console did not answer within 30 seconds.' }),
  ];
  const asked = (state.asked[project.id] ?? []).map((one) => {
    one.reads += 1;
    if (one.tomorrow) return checkedRow(one.page, 'waiting', { askedBy: 'person', waitsUntil: '2026-12-21T00:05:00Z' });
    if (one.reads > 1) return checkedRow(one.page, 'indexed', { askedBy: 'person', checkedAt: '2026-12-20T09:31:00Z' });
    return checkedRow(one.page, 'waiting', { askedBy: 'person' });
  });
  const wanted = url.searchParams.get('state');
  const states = [...asked, ...listed].filter((row) => !wanted || row.state === wanted);
  const people = (state.asked[project.id] ?? []).filter(({ tomorrow }) => !tomorrow).length;
  return { states, total: states.length, quota: { perDay: checksPerDay, used: checksUsed + people, usedByPeople: 12 + people, keptForPeople: 400 } };
}

/** Pages to check: off the property's site refused with the old sentence, past the quota of today kept for tomorrow. */
function inspect(state: SiteDataState, project: Project, body: unknown): Answer {
  const { addresses } = body as { addresses: string[] };
  const property = `sc-domain:${project.domain}`;
  const off = addresses.find((address) => !address.startsWith(`https://${project.domain}/`));
  if (off) return { status: 422, value: { status: 422, code: 'invalid', message: `The connected Search Console property ${property} does not cover ${off}.` } };
  const before = state.asked[project.id] ?? [];
  let left = checksPerDay - checksUsed - before.filter(({ tomorrow }) => !tomorrow).length;
  const asked = addresses.map((page) => {
    const tomorrow = left <= 0;
    left -= 1;
    return { page, reads: 0, tomorrow };
  });
  state.asked[project.id] = [...before, ...asked];
  const nextDay = asked.filter(({ tomorrow }) => tomorrow).map(({ page }) => page);
  const message = nextDay.length > 0 ? `Today's inspections are used; ${nextDay.length} pages are checked tomorrow.` : null;
  const pages = asked.map(({ page, tomorrow }) => checkedRow(page, 'waiting', { askedBy: 'person', waitsUntil: tomorrow ? '2026-12-21T00:05:00Z' : null }));
  return { status: 200, value: { pages, nextDay, message } };
}

const projectPath = /^\/api\/v1\/projects\/([^/]+)\/site-data\/(search(?:\/movers|\/opportunities(?:\/send)?)?|index(?:\/inspections)?|visits(?:\/answer-engines)?|social(?:\/[^/]+(?:\/remove|\/refresh)?)?|sources|status|brand-terms|connections\/[^/]+|sources\/[^/]+\/properties)$/;

export const isSiteDataAddress = (path: string) => projectPath.test(path);

const notFound = (message: string): Answer => ({ status: 404, value: { status: 404, code: 'not_found', message } });

/** Rows sent on: the content plan already holds a headline for a query on the menu, as a plan someone keeps would. */
function sent(body: unknown): Answer {
  const { to, rows } = body as { to: string; rows: { kind: string; query?: string | null; page?: string | null }[] };
  const planned = (row: { query?: string | null }) => to === 'content' && (row.query ?? '').includes('flat white');
  const skipped = rows.filter(planned).map((row) => ({ text: row.query ?? '', code: 'already_planned', reason: 'The content plan has this headline already.' }));
  const findings = to === 'keywords' ? rows.map((row, place) => ({ query: row.query ?? null, page: row.page ?? null, place })) : [];
  const added = to === 'keywords' ? 0 : rows.length - skipped.length;
  return { status: 200, value: { to, added, findings, skipped, run: to === 'content' ? null : '00000000-0000-4000-8000-0000000005e7' } };
}

function change(state: SiteDataState, project: Project, method: string, part: string, body: unknown): Answer | undefined {
  if (part === 'search/opportunities/send' && method === 'POST') return sent(body);
  if (part === 'index/inspections' && method === 'POST') return inspect(state, project, body);
  const pluginId = part.slice('connections/'.length);
  if (part === 'brand-terms' && method === 'PUT') {
    state.terms[project.id] = (body as { terms: string[] }).terms;
    return { status: 200, value: { terms: state.terms[project.id], madeFromProject: false } };
  }
  if (method === 'PUT') {
    const asked = body as { property: string; accountId?: string | null };
    const connection = connectionOf(project, pluginId, asked.property, 'first_import', asked.accountId ?? null);
    state.connections[project.id] = [...(state.connections[project.id] ?? []), connection];
    state.imported[`${project.id}|${pluginId}`] = 0;
    return { status: 200, value: connection };
  }
  if (method === 'DELETE') {
    const kept = (state.connections[project.id] ?? []).filter((one) => one.pluginId !== pluginId);
    state.connections[project.id] = kept;
    return { status: 200, value: { ...connectionOf(project, pluginId, '', 'off') } };
  }
  return undefined;
}

/** The answer of an address of the search figures, or undefined for any other address. */
export function answerSiteData(state: SiteDataState, projects: readonly Project[], method: string, url: URL, body: unknown): Answer | undefined {
  const [, projectId, part = ''] = projectPath.exec(url.pathname) ?? [];
  const project = projects.find(({ id }) => id === projectId);
  if (!project) return notFound('There is no such project here.');
  if (part.startsWith('social')) return answerSocial(state.social, project, method, part, url, body);
  const changed = change(state, project, method, part, body);
  if (changed) return changed;
  const connected = (state.connections[project.id] ?? []).some(({ gives }) => gives.includes('search'));
  if (part === 'sources') return { status: 200, value: { sources: sourcesOf(state, project) } };
  if (part === 'status') return { status: 200, value: statusOf(state, project) };
  if (part === 'brand-terms') return { status: 200, value: { terms: state.terms[project.id] ?? ['harbor cafe'], madeFromProject: !state.terms[project.id] } };
  if (part.endsWith('/properties')) return { status: 200, value: properties(project, url.searchParams.get('accountId')) };
  if (part === 'index') return { status: 200, value: indexStates(state, project, url) };
  if (part === 'visits') return { status: 200, value: visits(project, url) };
  if (part === 'visits/answer-engines') return { status: 200, value: answerEngineVisits(project, url) };
  if (part === 'search/movers') return { status: 200, value: movers[url.searchParams.get('group') ?? 'query'] };
  if (part === 'search/opportunities') return { status: 200, value: connected ? opportunities : { ...opportunities, kinds: [] } };
  const figures = performance(state, project, url);
  return { status: 200, value: connected ? figures : { ...figures, sources: [], rows: [], totalRows: 0 } };
}
