import { randomUUID } from 'node:crypto';
import { ConflictException, Inject, Injectable, NotFoundException, type BeforeApplicationShutdown,
  type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, desc, eq, inArray, lte, ne, sql, type SQL } from 'drizzle-orm';
import { InspectionError, inspectUrl, type UrlInspection } from '@ever-pinler/providers';
import { configuredGoogleConnection, ConnectionsService, whereConnection } from './connections.service.js';
import { articleUrl, siteOf } from './content-site.service.js';
import { ResearchDatabase } from './database.js';
import { QueueWorker } from './queue-worker.js';
import { ResearchService, type Page } from './research.service.js';
import { nextAttemptAt, sendingLease } from './retry-schedule.js';
import { contentArticles, contentArticleVersions, contentIndexChecks, projects, providerConnections,
  type IndexCheckState } from './schema.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
type Reader = Pick<Transaction, 'select'>;
type CheckRow = typeof contentIndexChecks.$inferSelect;
type Outcome = Partial<Pick<CheckRow, 'state' | 'availableAt' | 'checks' | 'attempts' | 'verdict' | 'coverage' |
  'lastCrawlAt' | 'reportUrl' | 'error' | 'checkedAt'>>;
interface ClaimedCheck { check: CheckRow; tenant: string }

const searchConsole = 'search-console';
const day = 86_400_000;
// Google usually takes days to index a new page, so Search Console is asked after one day, then three, seven
// and fourteen, until it answers that the page is indexed.
const checkDays = [1, 3, 7, 14];
const parallelChecks = 2;
const live: IndexCheckState[] = ['waiting', 'checking'];
const restartable: IndexCheckState[] = ['not_indexed', 'failed', 'stopped'];
const notConnected = 'Connect Search Console under Connections, then check this address again.';

function checkAt(startedAt: Date, days: number) {
  return new Date(startedAt.getTime() + days * day);
}

// The next scheduled check after now, or null once the last one has passed.
export function nextCheckAt(startedAt: Date, now = new Date()) {
  for (const days of checkDays) {
    const at = checkAt(startedAt, days);
    if (at > now) return at;
  }
  return null;
}

function newSchedule(now: Date) {
  return { state: 'waiting' as const, startedAt: now, availableAt: checkAt(now, checkDays[0]!), checks: 0, attempts: 0,
    lease: null, verdict: null, coverage: null, lastCrawlAt: null, reportUrl: null, error: null, checkedAt: null,
    updatedAt: now };
}

export function checkView(row: CheckRow, articleTitle: string) {
  const { lease: _lease, projectId: _project, ...view } = row;
  return { ...view, articleTitle };
}

// A tenant can be checked when its Search Console connection is on and holds a sign-in, or when the operator
// configured one for it.
async function searchConsoleConnected(db: Reader, tenant: string) {
  const [row] = await db.select({ enabled: providerConnections.enabled, sealed: providerConnections.sealedCredentials })
    .from(providerConnections).where(whereConnection(tenant, searchConsole));
  if (row?.enabled === false) return false;
  if (row?.sealed) return true;
  return configuredGoogleConnection(tenant) !== undefined;
}

// An address the article left says so, even when Google had indexed it: the page there is gone.
async function stopChecks(tx: Transaction, articleId: string, reason: string, only?: SQL) {
  const conditions = [eq(contentIndexChecks.articleId, articleId), ne(contentIndexChecks.state, 'stopped')];
  if (only) conditions.push(only);
  await tx.update(contentIndexChecks).set({ state: 'stopped', lease: null, error: reason, updatedAt: new Date() })
    .where(and(...conditions));
}

// Queued with the change itself. A slug that changed stops the checks of the old address, and an address that
// goes live again starts its schedule over, unless Google already indexed it.
export async function queueIndexChecks(tx: Transaction, projectId: string, articleId: string, slug: string) {
  const site = await siteOf(tx, projectId);
  if (!site?.articleAddress) return;
  const [project] = await tx.select({ tenant: projects.tenant }).from(projects).where(eq(projects.id, projectId));
  const connected = await searchConsoleConnected(tx, project!.tenant);
  if (!connected) return;
  const url = articleUrl(site.articleAddress, slug);
  const now = new Date();
  await stopChecks(tx, articleId, 'The article moved to another address.', ne(contentIndexChecks.url, url));
  const schedule = newSchedule(now);
  await tx.insert(contentIndexChecks).values({ projectId, articleId, url, ...schedule })
    .onConflictDoUpdate({ target: [contentIndexChecks.articleId, contentIndexChecks.url], set: schedule,
      setWhere: inArray(contentIndexChecks.state, restartable) });
}

export async function stopIndexChecks(tx: Transaction, articleId: string) {
  await stopChecks(tx, articleId, 'The article was taken down.');
}

@Injectable()
export class ContentIndexChecksService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ConnectionsService) private readonly connections: ConnectionsService) {}
  private get db() { return this.storage.db; }

  async checks(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select({ check: contentIndexChecks, title: contentArticles.title })
      .from(contentIndexChecks).innerJoin(contentArticles, eq(contentArticles.id, contentIndexChecks.articleId))
      .where(eq(contentIndexChecks.projectId, projectId))
      .orderBy(desc(contentIndexChecks.createdAt), desc(contentIndexChecks.id)).limit(page.limit).offset(page.offset);
    return rows.map(({ check, title }) => checkView(check, title));
  }

  // Asks Search Console about the article's live address now, and starts its checks if it has none yet.
  async checkNow(tenant: string, projectId: string, articleId: string) {
    await this.research.project(tenant, projectId);
    const [article] = await this.db.select({ title: contentArticles.title, slug: contentArticleVersions.slug })
      .from(contentArticles).leftJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
        eq(contentArticleVersions.revision, contentArticles.publishedRevision)))
      .where(and(eq(contentArticles.id, articleId), eq(contentArticles.projectId, projectId)));
    if (!article) throw new NotFoundException('Article was not found.');
    if (!article.slug) throw new ConflictException('Publish the article before asking whether Google indexed it.');
    const site = await siteOf(this.db, projectId);
    if (!site?.articleAddress) throw new ConflictException('Set the article address under Publishing first.');
    const connected = await searchConsoleConnected(this.db, tenant);
    if (!connected) throw new ConflictException(notConnected);
    const url = articleUrl(site.articleAddress, article.slug);
    const now = new Date();
    const [current] = await this.db.select().from(contentIndexChecks)
      .where(and(eq(contentIndexChecks.articleId, articleId), eq(contentIndexChecks.url, url)));
    const asking = current?.state === 'checking' && current.availableAt > now;
    if (asking) throw new ConflictException('Pinler is asking Search Console about this address right now. Read it again in a moment.');
    const saved = await this.askNow(current, { projectId, articleId, url }, now);
    if (!saved) throw new ConflictException('The check changed meanwhile. Read it again.');
    return checkView(saved, article.title);
  }

  private async askNow(current: CheckRow | undefined, address: Pick<CheckRow, 'projectId' | 'articleId' | 'url'>,
    now: Date) {
    if (!current) {
      const [created] = await this.db.insert(contentIndexChecks).values({ ...address, startedAt: now, availableAt: now })
        .onConflictDoNothing().returning();
      return created;
    }
    const [saved] = await this.db.update(contentIndexChecks).set({ state: 'waiting', availableAt: now, attempts: 0,
      error: null, lease: null, updatedAt: now })
      .where(and(eq(contentIndexChecks.id, current.id), eq(contentIndexChecks.state, current.state))).returning();
    return saved;
  }

  async claim(): Promise<ClaimedCheck | undefined> {
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ check: contentIndexChecks, tenant: projects.tenant }).from(contentIndexChecks)
        .innerJoin(projects, eq(projects.id, contentIndexChecks.projectId))
        .where(and(inArray(contentIndexChecks.state, live), lte(contentIndexChecks.availableAt, sql`now()`)))
        .orderBy(asc(contentIndexChecks.availableAt), asc(contentIndexChecks.id)).limit(1)
        .for('update', { of: contentIndexChecks, skipLocked: true });
      if (!row) return undefined;
      const now = new Date();
      const [check] = await tx.update(contentIndexChecks).set({ state: 'checking', lease: randomUUID(),
        attempts: sql`${contentIndexChecks.attempts} + 1`, availableAt: new Date(now.getTime() + sendingLease),
        updatedAt: now }).where(eq(contentIndexChecks.id, row.check.id)).returning();
      return { check: check!, tenant: row.tenant };
    });
  }

  async inspect({ check, tenant }: ClaimedCheck, signal: AbortSignal) {
    let credentials: Record<string, string> | undefined;
    try {
      credentials = await this.connections.googleCredentials(tenant, searchConsole);
    } catch {
      return this.record(check, { state: 'failed', error: 'Pinler could not open the saved Search Console sign-in.' });
    }
    if (!credentials) return this.record(check, { state: 'failed', error: notConnected });
    let result: UrlInspection;
    try {
      result = await inspectUrl(credentials, check.url, { signal });
    } catch (error) {
      // A shutdown leaves the check to be claimed again once its lease ends.
      if (signal.aborted) return;
      return this.refused(check, error);
    }
    await this.answered(check, result);
  }

  private answered(check: CheckRow, result: UrlInspection) {
    const now = new Date();
    let lastCrawlAt: Date | null = null;
    if (result.lastCrawlAt) lastCrawlAt = new Date(result.lastCrawlAt);
    const answer = { verdict: result.verdict, coverage: result.coverage, lastCrawlAt, reportUrl: result.link,
      checks: check.checks + 1, attempts: 0, error: null, checkedAt: now };
    if (result.indexed) return this.record(check, { ...answer, state: 'indexed' });
    const next = nextCheckAt(check.startedAt, now);
    if (!next) return this.record(check, { ...answer, state: 'not_indexed' });
    return this.record(check, { ...answer, state: 'waiting', availableAt: next });
  }

  private refused(check: CheckRow, error: unknown) {
    let message = 'Search Console could not be asked.';
    if (error instanceof InspectionError) message = error.message;
    const final = error instanceof InspectionError && !error.retry;
    if (final) return this.record(check, { state: 'failed', error: message });
    const next = nextAttemptAt(check.attempts);
    if (!next) return this.record(check, { state: 'failed', error: message });
    return this.record(check, { state: 'waiting', error: message, availableAt: next });
  }

  private async record(check: CheckRow, outcome: Outcome) {
    await this.db.update(contentIndexChecks).set({ ...outcome, lease: null, updatedAt: new Date() })
      .where(and(eq(contentIndexChecks.id, check.id), eq(contentIndexChecks.lease, check.lease!)));
  }
}

@Injectable()
export class ContentIndexInspector implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ClaimedCheck>;

  constructor(@Inject(ContentIndexChecksService) checks: ContentIndexChecksService) {
    this.worker = new QueueWorker({
      name: ContentIndexInspector.name,
      parallel: parallelChecks,
      claim: () => checks.claim(),
      run: (claimed, signal) => checks.inspect(claimed, signal),
      lost: 'A Search Console check could not be recorded.',
      unavailable: 'The Search Console check queue could not be serviced. It will be checked again.',
    });
  }

  onApplicationBootstrap() {
    this.worker.start();
  }

  beforeApplicationShutdown() {
    return this.worker.shutdown();
  }

  wake() {
    return this.worker.wake();
  }
}
