// SPDX-License-Identifier: Apache-2.0
// The site audit of the stand-in: crawls of one made-up site with its pages, links and issues, the same on every run so
// that captures stay the same. A crawl a test starts reads 10 pages each time the page asks how it goes.
import type {
  AuditCampaign,
  AuditComparison,
  AuditSummary,
  CampaignItem,
  CrawlInput,
  CrawlView,
  GroupCount,
  HealthPoint,
  IssueRow,
  LinkIdea,
  LinkRow,
  PageRow,
  RuleView,
  SiteHealth,
} from '@ever-pinler/runtime-api-client/audits';

type Answer = { status: number; value: unknown };

/** What a test changed: the crawls it started, by project. */
export interface AuditState {
  started: Record<string, CrawlView[]>;
}

const formula =
  'Every HTML page the crawl read counts 1 when no issue of severity error or warning names it, 0.5 when only warnings do, and 0 when an error does. Notices do not count. The health is the mean of these numbers times 100, rounded.';

const rules: RuleView[] = [
  { id: 'page-client-error', group: 'answers', severity: 'error', reach: 'page', title: 'The page answers with a client error.', why: 'Visitors and search engines get an error instead of the page, and every link to it leads nowhere.', fix: 'Bring the page back, or redirect its address with a 301 to the page that replaced it, and change the links that lead here.' },
  { id: 'redirect-chain', group: 'redirects', severity: 'warning', reach: 'page', title: 'The address redirects more than once.', why: 'Every hop costs visitors time, and search engines follow only a few hops before they give up.', fix: 'Redirect the first address straight to the last one, and link to the last one.' },
  { id: 'redirect-loop', group: 'redirects', severity: 'error', reach: 'page', title: 'The redirects lead back to where they started.', why: 'Browsers stop with an error, and the page cannot be found at all.', fix: 'Change one redirect of the loop so that it leads to a page that answers.' },
  { id: 'title-missing', group: 'titles', severity: 'error', reach: 'page', title: 'The page has no title.', why: 'The title is the first line of a search result and the name of the tab. Without one, search engines make one up.', fix: 'Add a title element to the head of the page that says what the page is about.' },
  { id: 'title-too-long', group: 'titles', severity: 'warning', reach: 'page', title: 'The title is longer than 60 characters.', why: 'Search results cut long titles, so their end is not seen.', fix: 'Shorten the title to 60 characters, with the most important words first.' },
  { id: 'description-missing', group: 'descriptions', severity: 'warning', reach: 'page', title: 'The page has no description.', why: 'Search engines take some text of the page for the snippet, which may not be the best summary.', fix: 'Add a meta description that sums up the page in one or two sentences.' },
  { id: 'h1-missing', group: 'headings', severity: 'warning', reach: 'page', title: 'The page has no main heading.', why: 'The main heading tells visitors and search engines what the page is about.', fix: 'Add one h1 heading at the top of the main content.' },
  { id: 'page-deep', group: 'links', severity: 'notice', reach: 'page', title: 'The page is more than four links away from the start.', why: 'Deep pages are found late by search engines and seldom by visitors.', fix: 'Link to the page from a page closer to the start, or from the navigation.' },
  { id: 'image-without-size', group: 'images', severity: 'notice', reach: 'page', title: 'Images do not name their width and height.', why: 'The page jumps while it loads, which annoys visitors and lowers the measure of its stability.', fix: 'Add width and height to each img element.' },
  { id: 'page-slow', group: 'speed', severity: 'warning', reach: 'page', title: 'The page took more than one second to answer.', why: 'Visitors wait, and search engines read fewer pages of a slow site.', fix: 'Find what the server does before it answers: queries, calls to other services, a missing cache.' },
  { id: 'title-duplicate', group: 'titles', severity: 'warning', reach: 'site', title: 'Several pages have the same title.', why: 'Search engines cannot tell these pages apart, and visitors cannot choose between them.', fix: 'Give each page a title of its own.' },
  { id: 'page-orphan', group: 'links', severity: 'warning', reach: 'site', title: 'No link of the site leads to the page.', why: 'Visitors cannot find the page, and search engines value it little.', fix: 'Link to the page from related pages, or remove it from the sitemap if it is gone.' },
  { id: 'link-broken', group: 'links', severity: 'error', reach: 'site', title: 'A link leads to a page that does not work.', why: 'Visitors land on an error, and crawlers waste their time.', fix: 'Point the link at a page that works, or bring the page back.' },
  { id: 'sitemap-missing-page', group: 'sitemaps', severity: 'notice', reach: 'site', title: 'The page is not in the sitemap.', why: 'Search engines find pages in the sitemap sooner than through links.', fix: 'Add the page to the sitemap.' },
];
function ruleOf(id: string): RuleView {
  const found = rules.find((rule) => rule.id === id);
  if (!found) throw new Error(`The stand-in has no rule ${id}`);
  return found;
}

const dayLength = 86_400_000;
/** The stand-in crawls up to this day, so captures stay the same. */
const today = Date.UTC(2026, 11, 20, 9, 30);
const momentOf = (time: number) => new Date(time).toISOString();

/** The site that was crawled: only this project has crawls when a test begins. */
const crawled = 'harbor-cafe';
/** The days before today a crawl of it ended, with its health and counts. */
const history: readonly (readonly [number, number, number, number, number])[] = [
  [29, 71, 11, 38, 52], [27, 72, 11, 36, 52], [24, 74, 10, 34, 50], [22, 73, 10, 35, 50], [20, 77, 9, 31, 47],
  [17, 79, 8, 29, 46], [15, 78, 9, 30, 45], [13, 81, 7, 27, 44], [10, 83, 7, 25, 43], [8, 82, 7, 26, 42],
  [4, 85, 6, 24, 41], [1, 86, 6, 23, 41],
];
/** The first part of each id differs, as in real ids, so the history can tell the audits apart by their start. */
const idStarts = ['5eed0111', '5eed0222', '5eed0333', '5eed0444', '5eed0555', '5eed0666', '5eed0777', '5eed0888', '5eed0999', '5eed0aaa', '5eed0bbb', '5eed0ccc'];
const idOf = (place: number) => `${idStarts[place] ?? '5eed0000'}-0000-4000-8000-${String(place + 1).padStart(12, '0')}`;

function planOf(domain: string, input: CrawlInput = {}) {
  return {
    start: input.start ?? `https://${domain}/`,
    mostPages: input.mostPages ?? 500,
    deepest: input.deepest ?? 20,
    parallel: input.parallel ?? 2,
    pauseMs: input.pauseMs ?? 500,
    include: input.include ?? [],
    exclude: input.exclude ?? [],
    readsSitemaps: input.readsSitemaps ?? true,
    withNamesBelow: input.withNamesBelow ?? false,
  };
}

function endedCrawls(project: string, domain: string): CrawlView[] {
  if (project !== crawled) return [];
  return history.map(([back, health, errors, warnings, notices], place) => {
    const createdAt = today - back * dayLength - 40 * 60_000;
    return {
      id: idOf(place),
      projectId: project,
      start: `https://${domain}/`,
      state: 'done',
      // The first crawl read at most 200 pages, so its scope differs from the others.
      plan: planOf(domain, place === 0 ? { mostPages: 200 } : {}),
      pages: 148,
      errors,
      warnings,
      notices,
      health,
      createdAt: momentOf(createdAt),
      endedAt: momentOf(createdAt + 7 * 60_000),
    };
  });
}

/** An audit as a saved view names it, while the project has it. Audits with the same plan can be compared. */
export function selectedAudit(project: string, id: string | undefined) {
  const audit = endedCrawls(project, crawled).find((crawl) => crawl.id === id);
  return audit && { id: audit.id, createdAt: audit.createdAt, series: JSON.stringify(audit.plan) };
}

// The pages of the site, in the order the crawl read them.
const named = ['', 'menu', 'menu/breakfast', 'menu/lunch', 'menu/dinner', 'menu/drinks', 'about', 'contact', 'events', 'blog', 'catering', 'gift-cards', 'jobs', 'press', 'reservations', 'privacy', 'terms', 'faq', 'menu/brunch-old', 'events/2025-spring'];
const words = ['harbor', 'coffee', 'roast', 'pastry', 'brunch', 'oyster', 'chowder', 'sunrise', 'jazz', 'winter', 'market', 'lemon', 'garden', 'wharf', 'tide'];

function pathOf(place: number) {
  const name = named[place];
  if (name !== undefined) return name;
  const index = place - named.length;
  if (index < 80) return `blog/${words[index % words.length]}-${words[(index * 7 + 3) % words.length]}-${index + 1}`;
  return `events/${words[index % words.length]}-night-${index - 79}`;
}

const pageCount = 148;
const missing = new Set([18, 19, 57]);
const moved = new Set([10, 31]);
const slow = new Set([4, 9]);

/** What links to the page say: its title without the name of the site. */
function anchorOf(path: string) {
  if (path === '') return 'Harbor Cafe, coffee and breakfast by the water';
  const last = path.split('/').at(-1) ?? path;
  const words = last.replace(/-\d+$/, '').split('-').join(' ');
  return `${words.charAt(0).toUpperCase()}${words.slice(1)}`;
}

function titleOf(path: string) {
  return path === '' ? anchorOf(path) : `${anchorOf(path)} | Harbor Cafe`;
}

function pageOf(domain: string, place: number): PageRow {
  const path = pathOf(place);
  const address = `https://${domain}/${path}`;
  const depth = path === '' ? 0 : Math.min(7, path.split('/').length + Math.floor(place / 30));
  const base = { place, asked: address, address, depth, linksOut: 12 + (place % 9), linksIn: place < 10 ? 140 - place : 1 + (place % 6) };
  if (missing.has(place)) return { ...base, status: 404, outcome: 'refused', title: null, words: 0, linksOut: 0, firstByteMs: 96, bytes: 2_310 };
  if (moved.has(place)) return { ...base, status: 301, outcome: 'redirected', title: null, words: 0, linksOut: 0, firstByteMs: 88, bytes: 0 };
  return {
    ...base,
    status: 200,
    outcome: 'read',
    title: titleOf(path),
    words: 180 + ((place * 37) % 900),
    firstByteMs: slow.has(place) ? 1_340 + place * 10 : 120 + ((place * 53) % 380),
    bytes: 24_000 + ((place * 911) % 60_000),
  };
}

function pagesOf(domain: string, read = pageCount) {
  return Array.from({ length: Math.min(read, pageCount) }, (_, place) => pageOf(domain, place));
}

/** Which pages each rule names in the last crawl, with what it found. Counts: 6 errors, 23 warnings, 41 notices. */
function issuesOf(domain: string): IssueRow[] {
  const at = (place: number) => `https://${domain}/${pathOf(place)}`;
  const issue = (rule: string, place: number, evidence: string, change = 'open', related: string[] = []): IssueRow => {
    const found = ruleOf(rule);
    return { key: `${rule}|${at(place)}|`, rule, title: found.title, group: found.group, severity: found.severity, address: at(place), evidence, change, part: null, related };
  };
  const range = (from: number, count: number, step = 1) => Array.from({ length: count }, (_, index) => from + index * step);
  return [
    ...[18, 19, 57].map((place) => issue('page-client-error', place, 'The answer was 404.')),
    ...[
      { place: 1, target: 18, change: 'open' },
      { place: 8, target: 19, change: 'open' },
      { place: 23, target: 57, change: 'new' },
    ].map(({ place, target, change }) => issue('link-broken', place, `A link leads to ${at(target)}, which answers 404.`, change, [at(target)])),
    ...[10, 31].map((place) => issue('redirect-chain', place, 'Three hops: 301, 301, 200.')),
    ...range(22, 6, 9).map((place) => issue('title-too-long', place, `The title has ${64 + (place % 20)} characters.`)),
    ...range(40, 5, 11).map((place) => issue('description-missing', place, 'No meta description in the head.')),
    ...[12, 15].map((place) => issue('h1-missing', place, 'No h1 element on the page.')),
    ...[24, 39, 54, 69].map((place) => issue('title-duplicate', place, 'Four pages are titled "Winter market | Harbor Cafe".', 'open', [at(24), at(39)])),
    ...[13, 16].map((place) => issue('page-orphan', place, 'Only the sitemap names this page.')),
    ...[4, 9].map((place) => issue('page-slow', place, `The first byte came after ${(1_340 + place * 10).toLocaleString('en')} ms.`, 'new')),
    ...range(20, 18, 7).map((place) => issue('image-without-size', place, `${2 + (place % 4)} images have no width or height.`)),
    ...range(100, 9, 5).map((place) => issue('page-deep', place, `The page is ${5 + (place % 3)} links away from the start.`)),
    ...range(30, 14, 8).map((place) => issue('sitemap-missing-page', place, 'The sitemap does not name this address.')),
    issue('title-missing', 7, 'No title element in the head.', 'fixed'),
    issue('redirect-loop', 11, 'The address led back to itself after two hops.', 'fixed'),
  ];
}

function groupsOf(issues: readonly IssueRow[]): GroupCount[] {
  const groups = new Map<string, GroupCount>();
  for (const issue of issues) {
    if (issue.change === 'fixed') continue;
    const group = issue.group ?? 'other';
    const count = groups.get(group) ?? { group, errors: 0, warnings: 0, notices: 0 };
    const field = `${issue.severity}s` as 'errors' | 'warnings' | 'notices';
    count[field] += 1;
    groups.set(group, count);
  }
  return [...groups.values()];
}

/** A crawl a test started reads 10 more pages each time it is looked at, and ends with the site's own issues. */
function advance(crawl: CrawlView) {
  if (crawl.state !== 'running') return;
  crawl.pages = Math.min(crawl.pages + 10, crawl.plan.mostPages, pageCount);
  if (crawl.pages < Math.min(crawl.plan.mostPages, pageCount)) return;
  crawl.state = 'done';
  crawl.endedAt = momentOf(today + 10 * 60_000);
  Object.assign(crawl, { health: 88, errors: 5, warnings: 21, notices: 40 });
}

interface Site {
  id: string;
  domain: string;
}

function crawlsOf(state: AuditState, site: Site): CrawlView[] {
  const started = state.started[site.id] ?? [];
  for (const crawl of started) advance(crawl);
  return [...started].reverse().concat(endedCrawls(site.id, site.domain).reverse());
}

const isOver = (crawl: CrawlView) => ['done', 'stopped', 'failed'].includes(crawl.state);
const pointOf = (crawl: CrawlView): HealthPoint => ({
  crawl: crawl.id,
  at: crawl.createdAt,
  health: crawl.health ?? null,
  pages: crawl.pages,
  errors: crawl.errors,
  warnings: crawl.warnings,
  notices: crawl.notices,
});

function siteHealth(state: AuditState, site: Site): SiteHealth {
  const crawls = crawlsOf(state, site);
  const ended = crawls.filter(isOver);
  const last = ended[0] ?? null;
  return {
    formula,
    last,
    running: crawls.find((crawl) => !isOver(crawl)) ?? null,
    trend: ended.slice(0, 30).reverse().map(pointOf),
    groups: last ? groupsOf(issuesOf(site.domain)) : [],
  };
}

function bad(message: string): Answer {
  return { status: 400, value: { status: 400, code: 'bad_request', message } };
}

function refusalOf(input: CrawlInput): Answer | undefined {
  if (input.mostPages !== undefined && input.mostPages !== null && (input.mostPages < 1 || input.mostPages > 10_000)) {
    return bad('Maximum pages must be an integer from 1 to 10000.');
  }
  const lists = [input.include ?? [], input.exclude ?? []];
  if (lists.some((list) => list.length > 20)) return bad('A crawl takes at most 20 patterns to include and 20 to leave out.');
  if (lists.flat().some((pattern) => pattern.length > 200)) return bad('A pattern is at most 200 characters long.');
  return undefined;
}

function startCrawl(state: AuditState, site: Site, input: CrawlInput): Answer {
  const refused = refusalOf(input);
  if (refused) return refused;
  if (crawlsOf(state, site).some((crawl) => !isOver(crawl))) {
    return { status: 409, value: { status: 409, code: 'crawl_running', message: 'Another crawl of this workspace is running or paused. Stop it first.' } };
  }
  const plan = planOf(site.domain, input);
  const crawl: CrawlView = {
    id: `c0de${String(Object.values(state.started).flat().length + 1).padStart(4, '0')}-0000-4000-9000-000000000000`,
    projectId: site.id,
    start: plan.start,
    state: 'running',
    plan,
    pages: 0,
    errors: 0,
    warnings: 0,
    notices: 0,
    health: null,
    createdAt: momentOf(today),
  };
  state.started[site.id] = [...(state.started[site.id] ?? []), crawl];
  return { status: 201, value: crawl };
}

const changes: Record<string, { from: readonly string[]; to: string }> = {
  pause: { from: ['running'], to: 'paused' },
  resume: { from: ['paused'], to: 'running' },
  stop: { from: ['running', 'paused'], to: 'stopped' },
};

function changeCrawl(crawl: CrawlView, change: string): Answer {
  const rule = changes[change];
  if (!rule || !rule.from.includes(crawl.state)) {
    return { status: 409, value: { status: 409, code: 'crawl_state', message: `The crawl is ${crawl.state}.` } };
  }
  crawl.state = rule.to;
  if (rule.to === 'stopped') crawl.endedAt = momentOf(today + 5 * 60_000);
  return { status: 200, value: crawl };
}

function numberIn(url: URL, name: string, fallback: number) {
  const value = Number(url.searchParams.get(name) ?? fallback);
  return Number.isInteger(value) ? value : fallback;
}

function pageOfList<Row>(rows: readonly Row[], url: URL) {
  const offset = numberIn(url, 'offset', 0);
  return { items: rows.slice(offset, offset + numberIn(url, 'limit', 50)), total: rows.length };
}

const orders: Record<string, (one: PageRow, other: PageRow) => number> = {
  place: (one, other) => one.place - other.place,
  slowest: (one, other) => (other.firstByteMs ?? 0) - (one.firstByteMs ?? 0),
  fewestWords: (one, other) => one.words - other.words,
  fewestLinksIn: (one, other) => one.linksIn - other.linksIn,
  deepest: (one, other) => (other.depth ?? 0) - (one.depth ?? 0),
};

function listPages(crawl: CrawlView, site: Site, url: URL) {
  const search = url.searchParams.get('search')?.toLowerCase() ?? '';
  const outcome = url.searchParams.get('outcome');
  const fits = (page: PageRow) =>
    (!search || `${page.address} ${page.title ?? ''}`.toLowerCase().includes(search)) && (!outcome || page.outcome === outcome);
  const order = orders[url.searchParams.get('order') ?? 'place'] ?? orders.place;
  return pageOfList(pagesOf(site.domain, crawl.pages).filter(fits).sort(order), url);
}

function linksOf(site: Site, place: number): { linksOut: LinkRow[]; linksIn: LinkRow[] } {
  const at = (other: number) => `https://${site.domain}/${pathOf(other)}`;
  const nav = [0, 1, 6, 7].map((other) => ({ address: at(other), anchor: anchorOf(pathOf(other)), inside: true, nofollow: false, place: 'navigation' }));
  const body = [1, 2, 3].map((step) => (place + step) % pageCount).map((other) => ({ address: at(other), anchor: anchorOf(pathOf(other)), inside: true, nofollow: false, place: 'body' }));
  const away = { address: 'https://maps.example.org/harbor-cafe', anchor: 'Find us on the map', inside: false, nofollow: true, place: 'footer' };
  const linksIn = [0, (place + pageCount - 1) % pageCount].map((other) => ({ address: at(other), anchor: anchorOf(pathOf(place)), inside: true, nofollow: false, place: other === 0 ? 'navigation' : 'body' }));
  return { linksOut: [...nav, ...body, away], linksIn };
}

/** The words of a title that say what a page is about. */
function titleWords(page: PageRow) {
  const words = anchorOf(pathOf(page.place)).toLowerCase().split(/[^a-z0-9]+/);
  return new Set(words.filter((word) => word.length > 3));
}

/** Ideas as the crawl finds them when it ends: for each page that fewer than two pages link to, up to five read pages whose titles share the most words with its title. */
function linkIdeasOf(site: Site, read: number): LinkIdea[] {
  const pages = pagesOf(site.domain, read).filter((page) => page.outcome === 'read');
  return pages
    .filter((page) => page.linksIn < 2)
    .flatMap((target) => {
      const wanted = titleWords(target);
      const ideas = pages
        .filter((page) => page.place !== target.place)
        .map((page) => ({ from: page.address, to: target.address, shared: [...titleWords(page)].filter((word) => wanted.has(word)).sort() }))
        .filter((idea) => idea.shared.length > 0);
      return ideas.sort((one, other) => other.shared.length - one.shared.length).slice(0, 5);
    });
}

function listLinkIdeas(crawl: CrawlView, site: Site, url: URL) {
  const from = url.searchParams.get('from');
  const to = url.searchParams.get('to');
  const fits = (idea: LinkIdea) => (from === null || idea.from === from) && (to === null || idea.to === to);
  const offset = Number(url.searchParams.get('offset') ?? 0);
  const limit = Number(url.searchParams.get('limit') ?? 100);
  return linkIdeasOf(site, crawl.pages).filter(fits).slice(offset, offset + limit);
}

function listIssues(site: Site, url: URL) {
  const read = (name: string) => url.searchParams.get(name);
  const change = read('change');
  const fits = (issue: IssueRow) =>
    (change ? issue.change === change : issue.change !== 'fixed') &&
    (!read('group') || issue.group === read('group')) &&
    (!read('severity') || issue.severity === read('severity')) &&
    (!read('rule') || issue.rule === read('rule')) &&
    (!read('address') || issue.address === read('address'));
  const weight = (severity: string) => ['error', 'warning', 'notice'].indexOf(severity);
  const issues = issuesOf(site.domain).filter(fits).sort((one, other) => weight(one.severity) - weight(other.severity));
  return pageOfList(issues, url);
}

function fixOf(site: Site, key: string): Answer {
  const issue = issuesOf(site.domain).find((one) => one.key === key);
  if (!issue) return { status: 404, value: { status: 404, code: 'not_found', message: 'There is no such issue in this crawl.' } };
  const rule = ruleOf(issue.rule);
  const lines = [
    `Fix this problem of the page ${issue.address}: ${rule.title}`,
    `What the site audit found: ${issue.evidence}`,
    ...(issue.related.length > 0 ? [`Other pages it concerns: ${issue.related.join(', ')}`] : []),
    `Why it matters: ${rule.why}`,
    `How to fix it: ${rule.fix}`,
    'Change only what this problem needs. When it is done, the next crawl of the site no longer reports it.',
  ];
  return { status: 200, value: { issue, why: rule.why, fix: rule.fix, prompt: lines.join('\n') } };
}

/** The history of the audits, as the routes of the old product answer it, from the crawls of the stand-in. */
const runStates: Record<string, string> = { done: 'completed', failed: 'failed' };

function summaryOf(crawl: CrawlView): AuditSummary {
  const completed = crawl.state === 'done';
  const stopped = crawl.state === 'stopped';
  return {
    id: crawl.id,
    createdAt: crawl.createdAt,
    status: runStates[crawl.state] ?? 'running',
    scope: { startUrl: crawl.plan.start, discovery: crawl.plan.readsSitemaps ? 'sitemaps' : 'links', pageLimit: crawl.plan.mostPages, sitemapUrl: null, series: null },
    coverage: completed ? 'recorded-scope' : 'partial',
    reasons: stopped ? ['The crawl was stopped before its end.'] : [],
    inspected: Math.max(0, crawl.pages - 5),
    unavailable: Math.min(crawl.pages, 5),
    remaining: completed ? 0 : null,
    findings: crawl.errors + crawl.warnings + crawl.notices,
  };
}

const scopeKey = (audit: AuditSummary) => JSON.stringify(audit.scope);

function inDates(audit: AuditSummary, url: URL) {
  const day = audit.createdAt.slice(0, 10);
  const from = url.searchParams.get('from');
  const to = url.searchParams.get('to');
  return (!from || day >= from) && (!to || day <= to);
}

function pagedAudits<Row>(rows: readonly Row[], url: URL) {
  const limit = numberIn(url, 'limit', 10);
  const offset = numberIn(url, 'offset', 0);
  return { limit, offset, hasMore: offset + limit < rows.length, items: rows.slice(offset, offset + limit) };
}

function auditsOf(state: AuditState, site: Site) {
  return crawlsOf(state, site).map(summaryOf);
}

function auditHistory(state: AuditState, site: Site, url: URL) {
  return pagedAudits(auditsOf(state, site).filter((audit) => inDates(audit, url)), url);
}

/** What each audit reports: the baseline the open and fixed issues, the current one the new and open ones. */
function compareAudits(state: AuditState, site: Site, baselineId: string, currentId: string, url: URL): Answer {
  const audits = auditsOf(state, site);
  const baseline = audits.find((audit) => audit.id === baselineId);
  const current = audits.find((audit) => audit.id === currentId);
  if (!baseline || !current) return notFound('Audit run unavailable for this project.');
  if (baseline.status !== 'completed' || current.status !== 'completed') return bad('Both audits must be completed.');
  if (baseline.createdAt >= current.createdAt) return bad('Select an earlier baseline and a later audit.');
  if (scopeKey(baseline) !== scopeKey(current)) return bad('These audit runs have different recorded scopes.');
  const issues = issuesOf(site.domain);
  const addresses = [...new Set(issues.map((issue) => issue.address))].sort();
  const stateOf = (change: string) => ({ new: 'newly-reported', fixed: 'no-longer-reported' })[change] ?? 'both';
  const pages = addresses.map((address) => ({
    url: address,
    baseline: 'inspected',
    current: 'inspected',
    findings: issues
      .filter((issue) => issue.address === address)
      .map((issue) => ({
        key: issue.rule,
        title: issue.title ?? ruleOf(issue.rule).title,
        state: stateOf(issue.change),
        reason: null,
        baselineEvidence: issue.change === 'new' ? [] : [0],
        currentEvidence: issue.change === 'fixed' ? [] : [0],
      })),
  }));
  const limit = numberIn(url, 'limit', 10);
  const offset = numberIn(url, 'offset', 0);
  const value: AuditComparison = { baseline, current, limit, offset, totalPages: pages.length, pages: pages.slice(offset, offset + limit) };
  return { status: 200, value };
}

/** Every audit with the scope of the anchor, each against the completed one before it in the same dates. */
function auditCampaign(state: AuditState, site: Site, url: URL): Answer {
  const audits = auditsOf(state, site);
  const anchor = audits.find((audit) => audit.id === url.searchParams.get('anchorRunId'));
  if (!anchor) return notFound('Audit run unavailable for this project.');
  const inScope = audits.filter((audit) => scopeKey(audit) === scopeKey(anchor) && inDates(audit, url));
  const items = inScope.map((audit, place): CampaignItem => {
    const before = inScope.slice(place + 1).find((older) => older.status === 'completed');
    const counted = audit.status === 'completed' && before !== undefined;
    return {
      runId: audit.id,
      createdAt: audit.createdAt,
      status: audit.status,
      inspectedPages: audit.inspected ?? null,
      findingCount: audit.findings ?? null,
      coverage: audit.coverage,
      comparison: counted ? { baselineRunId: before.id, comparablePages: 143, newlyReported: 1 + (place % 3), noLongerReported: 2 + (place % 4), unknown: 0 } : null,
    };
  });
  const value: AuditCampaign = { anchorRunId: anchor.id, scope: anchor.scope, ...pagedAudits(items, url) };
  return { status: 200, value };
}

const projectPath = /^\/api\/v1\/projects\/([^/]+)\/(site-health|crawls|audit-history|audit-campaign)(?:\/([^/]+)\/compare\/([^/]+))?$/;
const crawlPath = /^\/api\/v1\/crawls\/([^/]+)(?:\/(pause|resume|stop|pages|issues|issues\/fix|link-ideas)|\/pages\/(\d+))?$/;

export const isAuditsAddress = (path: string) => path === '/api/v1/audit-rules' || projectPath.test(path) || crawlPath.test(path);

const notFound = (message: string): Answer => ({ status: 404, value: { status: 404, code: 'not_found', message } });

function answerCrawl(state: AuditState, sites: readonly Site[], method: string, url: URL): Answer {
  const [, id, part, place] = crawlPath.exec(url.pathname) ?? [];
  const all = sites.flatMap((site) => crawlsOf(state, site).map((crawl) => ({ crawl, site })));
  const found = all.find(({ crawl }) => crawl.id === id);
  if (!found) return notFound('There is no such crawl here.');
  const { crawl, site } = found;
  if (method === 'POST' && part && part in changes) return changeCrawl(crawl, part);
  if (place !== undefined) {
    const page = pagesOf(site.domain, crawl.pages)[Number(place)];
    if (!page) return notFound('The crawl read no page at this place.');
    return { status: 200, value: { page, ...linksOf(site, page.place), issues: issuesOf(site.domain).filter((issue) => issue.address === page.address && issue.change !== 'fixed') } };
  }
  if (part === 'pages') return { status: 200, value: listPages(crawl, site, url) };
  if (part === 'issues') return { status: 200, value: listIssues(site, url) };
  if (part === 'issues/fix') return fixOf(site, url.searchParams.get('key') ?? '');
  if (part === 'link-ideas') return { status: 200, value: listLinkIdeas(crawl, site, url) };
  return { status: 200, value: crawl };
}

/** The answer of an address of the audit, or undefined for any other address. */
export function answerAudits(state: AuditState, sites: readonly Site[], method: string, url: URL, body: unknown): Answer | undefined {
  if (url.pathname === '/api/v1/audit-rules') return { status: 200, value: rules };
  const [, projectId, part, baselineId, currentId] = projectPath.exec(url.pathname) ?? [];
  if (projectId === undefined) return crawlPath.test(url.pathname) ? answerCrawl(state, sites, method, url) : undefined;
  const site = sites.find((one) => one.id === projectId);
  if (!site) return notFound('There is no such project here.');
  if (part === 'site-health') return { status: 200, value: siteHealth(state, site) };
  if (part === 'audit-history' && baselineId !== undefined) return compareAudits(state, site, baselineId, currentId ?? '', url);
  if (part === 'audit-history') return { status: 200, value: auditHistory(state, site, url) };
  if (part === 'audit-campaign') return auditCampaign(state, site, url);
  if (method === 'POST') return startCrawl(state, site, (body ?? {}) as CrawlInput);
  return { status: 200, value: crawlsOf(state, site) };
}
