import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, desc, eq, inArray, isNotNull, isNull, lt, sql } from 'drizzle-orm';
import { InspectionError, matchesHost, searchConsolePages, searchConsolePagesUnder, sitemapPages,
  type SearchPage } from '@ever-pinler/providers';
import { saveArticleClicks, type ClicksReports } from './article-clicks.js';
import { ConnectionsService } from './connections.service.js';
import { articleAddressPrefix, articleUrl, siteOf } from './content-site.service.js';
import { ResearchDatabase } from './database.js';
import type { LinkPageDto, LinkPageUpdateDto } from './dto.js';
import { ResearchService, type Page } from './research.service.js';
import { contentArticles, contentHeadlines, contentLinkPages, contentLinkRefreshes, type LinkRefreshTrigger } from './schema.js';
import { siteLinks, suggestionsFor } from './site-links.js';

type LinkPageRow = typeof contentLinkPages.$inferSelect;

const searchConsole = 'search-console';
const day = 86_400_000;
const refreshTimeout = 90_000;
// Search Console reports reach back about two days, so the last four complete weeks end three days ago.
const reportEndsDaysAgo = 3;
const reportDays = 28;
const unreadSignIn = 'Pinler could not open the saved Search Console sign-in.';
// PostgreSQL leaves xmax at 0 on a row an upsert inserted, and sets it on a row the upsert updated.
const insertedRow = sql<boolean>`(xmax = 0)`;

// The sitemaps are read through this object, so a test can stand in for the site.
export const sitemapReader = { pages: sitemapPages };

export function linkPageView(row: LinkPageRow) {
  const { projectId: _project, ...view } = row;
  return view;
}

function isoDay(time: number) {
  return new Date(time).toISOString().slice(0, 10);
}

export function reportRange(now = new Date()) {
  const end = now.getTime() - reportEndsDaysAgo * day;
  return { startDate: isoDay(end - (reportDays - 1) * day), endDate: isoDay(end) };
}

// The four weeks just before the report range, to compare an article's clicks with.
export function previousReportRange(now = new Date()) {
  const end = now.getTime() - (reportEndsDaysAgo + reportDays) * day;
  return { startDate: isoDay(end - (reportDays - 1) * day), endDate: isoDay(end) };
}

// Where to look for sitemaps: the root of the project domain, and the host of the articles when it differs.
function startsOf(domain: string, articleAddress: string | null) {
  const starts = [new URL('https://' + domain + '/')];
  if (!articleAddress) return starts;
  const origin = new URL(articleUrl(articleAddress, 'page')).origin;
  if (origin !== starts[0]!.origin) starts.push(new URL(origin + '/'));
  return starts;
}

function onDomain(url: string, domain: string) {
  const address = URL.parse(url);
  if (!address) return false;
  return matchesHost(address.hostname, domain);
}

// A page added by hand is a public page of the project's own site.
function pageAddress(value: string, domain: string) {
  const address = URL.parse(value.trim());
  if (!address) throw new BadRequestException('Enter the full address, starting with https://.');
  const web = address.protocol === 'https:' || address.protocol === 'http:';
  if (!web) throw new BadRequestException('The address must start with https:// or http://.');
  if (!matchesHost(address.hostname, domain)) {
    throw new BadRequestException('Use an address on ' + domain + ', the domain of this project.');
  }
  const carriesExtras = address.port !== '' || address.username !== '' || address.password !== '';
  if (carriesExtras) throw new BadRequestException('Leave the port, user name and password out of the address.');
  address.hash = '';
  return address.href;
}

function searchFailure(error: unknown, signal: AbortSignal) {
  if (signal.aborted) return 'Reading the sitemaps left no time to ask Search Console. Refresh again.';
  if (error instanceof InspectionError) return error.message;
  return 'Search Console could not be asked.';
}

function unreadSitemaps(start: URL, signal: AbortSignal) {
  if (signal.aborted) return 'The sitemaps of ' + start.host + ' took too long to read.';
  return 'The sitemaps of ' + start.host + ' could not be read.';
}

interface Found { pages: string[]; notes: string[]; complete: boolean }
interface Saved { added: number; returned: number }
interface Searched { connected: boolean; pages: SearchPage[]; notes: string[]; articles?: ClicksReports }

function articleClicksFailure(error: unknown, signal: AbortSignal) {
  if (signal.aborted) return 'Reading the pages left no time to read the clicks of the articles. Refresh again.';
  if (error instanceof InspectionError) return 'The clicks of the articles could not be read: ' + error.message;
  return 'Search Console could not be asked for the clicks of the articles.';
}

@Injectable()
export class ContentLinkPagesService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ConnectionsService) private readonly connections: ConnectionsService) {}
  private get db() { return this.storage.db; }

  async list(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select().from(contentLinkPages).where(eq(contentLinkPages.projectId, projectId))
      .orderBy(asc(contentLinkPages.excluded), sql`${contentLinkPages.clicks} desc nulls last`, asc(contentLinkPages.url))
      .limit(page.limit).offset(page.offset);
    return rows.map(linkPageView);
  }

  async add(tenant: string, projectId: string, input: LinkPageDto) {
    const project = await this.research.project(tenant, projectId);
    const url = pageAddress(input.url, project.domain.toLowerCase());
    const [row] = await this.db.insert(contentLinkPages).values({ projectId, url, title: input.title ?? null,
      source: 'manual' }).onConflictDoNothing().returning();
    if (!row) throw new ConflictException('This page is already in the list.');
    return linkPageView(row);
  }

  // Leaving a page out keeps it out of suggestions and checks, and a refresh never brings it back.
  async update(tenant: string, projectId: string, pageId: string, input: LinkPageUpdateDto) {
    await this.research.project(tenant, projectId);
    const changes: Partial<LinkPageRow> = { updatedAt: new Date() };
    if (input.excluded !== undefined) changes.excluded = input.excluded;
    if (input.title !== undefined) changes.title = input.title;
    const [row] = await this.db.update(contentLinkPages).set(changes)
      .where(and(eq(contentLinkPages.id, pageId), eq(contentLinkPages.projectId, projectId))).returning();
    if (!row) throw new NotFoundException('Page was not found.');
    return linkPageView(row);
  }

  // Reads the site's sitemaps and, when Search Console is connected, the pages Google showed in the last four weeks.
  // Pages already listed keep their title and whether they are left out. A page first found in the sitemaps that a
  // complete read no longer lists is marked, never removed, and the mark goes once the sitemaps list it again.
  async refresh(tenant: string, projectId: string, trigger: LinkRefreshTrigger = 'manual') {
    const project = await this.research.project(tenant, projectId);
    const domain = project.domain.toLowerCase();
    const signal = AbortSignal.timeout(refreshTimeout);
    const site = await siteOf(this.db, projectId);
    const articleAddress = site?.articleAddress ?? null;
    const sitemaps = await this.fromSitemaps(domain, articleAddress, signal);
    const search = await this.fromSearchConsole(tenant, domain, articleAddress, signal);
    const now = new Date();
    const fromSitemaps = await this.saveSitemapPages(projectId, sitemaps.pages, now);
    let missing = 0;
    if (sitemaps.complete) missing = await this.markMissing(projectId, now);
    const fromSearch = await this.saveSearchPages(projectId, search.pages, now);
    let articles = 0;
    const reports = search.articles;
    if (reports && articleAddress) articles = await saveArticleClicks(this.db, projectId, articleAddress, reports, now);
    const [count] = await this.db.select({ pages: sql<number>`count(*)::int` }).from(contentLinkPages)
      .where(eq(contentLinkPages.projectId, projectId));
    const added = fromSitemaps.added + fromSearch;
    const returned = fromSitemaps.returned;
    await this.db.insert(contentLinkRefreshes).values({ projectId, trigger, sitemapPages: sitemaps.pages.length,
      searchPages: search.pages.length, added, missing, returned, notes: [...sitemaps.notes, ...search.notes],
      createdAt: now });
    return {
      pages: count?.pages ?? 0,
      added,
      missing,
      returned,
      sitemaps: { found: sitemaps.pages.length, notes: sitemaps.notes },
      searchConsole: { connected: search.connected, found: search.pages.length, articles, notes: search.notes },
      refreshedAt: now,
    };
  }

  async refreshes(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select().from(contentLinkRefreshes).where(eq(contentLinkRefreshes.projectId, projectId))
      .orderBy(desc(contentLinkRefreshes.createdAt), desc(contentLinkRefreshes.id)).limit(page.limit).offset(page.offset);
    return rows.map(({ projectId: _project, ...refresh }) => refresh);
  }

  async suggestions(tenant: string, projectId: string, articleId: string) {
    const project = await this.research.project(tenant, projectId);
    const [article] = await this.db.select({ title: contentArticles.title, slug: contentArticles.slug,
      markdown: contentArticles.markdown, keyword: contentHeadlines.keyword }).from(contentArticles)
      .innerJoin(contentHeadlines, eq(contentHeadlines.id, contentArticles.headlineId))
      .where(and(eq(contentArticles.id, articleId), eq(contentArticles.projectId, projectId)));
    if (!article) throw new NotFoundException('Article was not found.');
    const links = await siteLinks(this.db, projectId);
    return suggestionsFor(links, article, project.domain.toLowerCase());
  }

  // The read is complete only when every sitemap it reads was read in full, so a page it does not list is gone.
  private async fromSitemaps(domain: string, articleAddress: string | null, signal: AbortSignal): Promise<Found> {
    const pages = new Set<string>();
    const notes = new Set<string>();
    let complete = true;
    for (const start of startsOf(domain, articleAddress)) {
      try {
        const found = await sitemapReader.pages(domain, start, { signal });
        for (const page of found.pages) pages.add(page);
        for (const reason of found.reasons) notes.add(reason);
        if (!found.complete) complete = false;
      } catch {
        notes.add(unreadSitemaps(start, signal));
        complete = false;
      }
    }
    return { pages: [...pages], notes: [...notes], complete };
  }

  private async fromSearchConsole(tenant: string, domain: string, articleAddress: string | null,
    signal: AbortSignal): Promise<Searched> {
    let credentials: Record<string, string> | undefined;
    try {
      credentials = await this.connections.googleCredentials(tenant, searchConsole);
    } catch {
      return { connected: true, pages: [], notes: [unreadSignIn] };
    }
    if (!credentials) return { connected: false, pages: [], notes: [] };
    let pages: SearchPage[];
    try {
      const found = await searchConsolePages(credentials, reportRange(), { signal });
      pages = found.filter(page => onDomain(page.url, domain));
    } catch (error) {
      return { connected: true, pages: [], notes: [searchFailure(error, signal)] };
    }
    if (!articleAddress) return { connected: true, pages, notes: [] };
    try {
      const articles = await this.articleReports(credentials, articleAddress, signal);
      return { connected: true, pages, notes: [], articles };
    } catch (error) {
      return { connected: true, pages, notes: [articleClicksFailure(error, signal)] };
    }
  }

  private async articleReports(credentials: Record<string, string>, articleAddress: string,
    signal: AbortSignal): Promise<ClicksReports> {
    const prefix = articleAddressPrefix(articleAddress);
    const current = await searchConsolePagesUnder(credentials, reportRange(), prefix, { signal });
    const previous = await searchConsolePagesUnder(credentials, previousReportRange(), prefix, { signal });
    return { current, previous };
  }

  // Rows are written in address order, so two refreshes at once lock them in the same order.
  private async saveSitemapPages(projectId: string, urls: string[], now: Date): Promise<Saved> {
    if (!urls.length) return { added: 0, returned: 0 };
    const sorted = [...urls].sort();
    const back = await this.db.update(contentLinkPages).set({ missingSince: null, updatedAt: now })
      .where(and(eq(contentLinkPages.projectId, projectId), isNotNull(contentLinkPages.missingSince),
        inArray(contentLinkPages.url, sorted))).returning({ id: contentLinkPages.id });
    const values = sorted.map(url => ({ projectId, url, source: 'sitemap' as const, seenAt: now, updatedAt: now }));
    const saved = await this.db.insert(contentLinkPages).values(values).onConflictDoUpdate({
      target: [contentLinkPages.projectId, contentLinkPages.url], set: { seenAt: now, updatedAt: now } })
      .returning({ inserted: insertedRow });
    return { added: saved.filter(row => row.inserted).length, returned: back.length };
  }

  // Every page the read just listed was seen now, so the pages first found in the sitemaps and seen earlier are gone.
  private async markMissing(projectId: string, now: Date) {
    const marked = await this.db.update(contentLinkPages).set({ missingSince: now, updatedAt: now })
      .where(and(eq(contentLinkPages.projectId, projectId), eq(contentLinkPages.source, 'sitemap'),
        isNull(contentLinkPages.missingSince), lt(contentLinkPages.seenAt, now)))
      .returning({ id: contentLinkPages.id });
    return marked.length;
  }

  private async saveSearchPages(projectId: string, pages: SearchPage[], now: Date) {
    if (!pages.length) return 0;
    const sorted = [...pages].sort((a, b) => a.url.localeCompare(b.url));
    const values = sorted.map(page => ({ projectId, url: page.url, source: 'search-console' as const,
      clicks: Math.round(page.clicks), impressions: Math.round(page.impressions), seenAt: now, updatedAt: now }));
    const saved = await this.db.insert(contentLinkPages).values(values).onConflictDoUpdate({
      target: [contentLinkPages.projectId, contentLinkPages.url],
      set: { clicks: sql`excluded.clicks`, impressions: sql`excluded.impressions`, seenAt: now, updatedAt: now } })
      .returning({ inserted: insertedRow });
    return saved.filter(row => row.inserted).length;
  }
}
