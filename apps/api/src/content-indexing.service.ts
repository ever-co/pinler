import { randomUUID } from 'node:crypto';
import { ConflictException, HttpException, Inject, Injectable, NotFoundException, type BeforeApplicationShutdown,
  type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, desc, eq, inArray, lte, sql } from 'drizzle-orm';
import { indexNowEndpoint, indexNowKeyLocation, indexNowOutcome, submitToIndexNow } from '@ever-pinler/providers';
import { articleUrl, siteOf } from './content-site.service.js';
import { ResearchDatabase } from './database.js';
import { QueueWorker } from './queue-worker.js';
import { ResearchService, type Page } from './research.service.js';
import { nextAttemptAt, sendingLease } from './retry-schedule.js';
import { contentArticles, contentIndexPings, contentSites, type ContentEvent } from './schema.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
type PingRow = typeof contentIndexPings.$inferSelect;
type SiteRow = typeof contentSites.$inferSelect;
type Outcome = Partial<Pick<PingRow, 'state' | 'availableAt' | 'responseStatus' | 'error' | 'sentAt'>>;
interface ClaimedPing { ping: PingRow; site: SiteRow }
type IndexingSite = SiteRow & { articleAddress: string; indexNowKey: string };

const requestTimeout = 10_000;
const parallelPings = 2;
const turnedOffMessage = 'IndexNow was turned off. Turn it on and send the address again.';

function sendsPings(site: SiteRow | undefined): site is IndexingSite {
  if (!site?.indexNow) return false;
  const hasAddress = site.articleAddress !== null;
  const hasKey = site.indexNowKey !== null;
  return hasAddress && hasKey;
}

// An operator may send to another IndexNow endpoint, for example a stand-in on their own network.
function endpointOptions() {
  const custom = process.env.PINLER_INDEXNOW_ENDPOINT;
  if (!custom) return { endpoint: indexNowEndpoint };
  return { endpoint: custom, allowPrivate: true };
}

function reachError(error: unknown) {
  if (error instanceof HttpException) return error.message;
  const name = (error as { name?: string })?.name;
  if (name === 'TimeoutError') return 'IndexNow did not answer within ' + requestTimeout / 1000 + ' seconds.';
  return 'IndexNow could not be reached.';
}

export function pingView(row: PingRow, articleTitle: string) {
  const { lease: _lease, projectId: _project, ...view } = row;
  return { ...view, articleTitle };
}

// Queued with the change itself. The address is fixed now, so a later change of the article address does not
// rewrite what was announced. A slug that changed announces both the old and the new address.
export async function queuePings(tx: Transaction, projectId: string, articleId: string, event: ContentEvent,
  slugs: string[]) {
  const site = await siteOf(tx, projectId);
  if (!sendsPings(site)) return;
  const urls = [...new Set(slugs.map(slug => articleUrl(site.articleAddress, slug)))];
  await tx.insert(contentIndexPings).values(urls.map(url => ({ projectId, articleId, event, url })));
}

@Injectable()
export class ContentIndexingService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService) {}
  private get db() { return this.storage.db; }

  async pings(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select({ ping: contentIndexPings, title: contentArticles.title }).from(contentIndexPings)
      .innerJoin(contentArticles, eq(contentArticles.id, contentIndexPings.articleId))
      .where(eq(contentIndexPings.projectId, projectId))
      .orderBy(desc(contentIndexPings.createdAt), desc(contentIndexPings.id)).limit(page.limit).offset(page.offset);
    return rows.map(({ ping, title }) => pingView(ping, title));
  }

  // Sends an address again from a fresh set of attempts, for example once the key file is in place.
  async retry(tenant: string, projectId: string, pingId: string) {
    await this.research.project(tenant, projectId);
    const [found] = await this.db.select({ ping: contentIndexPings, title: contentArticles.title })
      .from(contentIndexPings).innerJoin(contentArticles, eq(contentArticles.id, contentIndexPings.articleId))
      .where(and(eq(contentIndexPings.id, pingId), eq(contentIndexPings.projectId, projectId)));
    if (!found) throw new NotFoundException('IndexNow submission was not found.');
    if (found.ping.state === 'sending') {
      throw new ConflictException('Pinler is sending this address right now. Read it again in a moment.');
    }
    const site = await siteOf(this.db, projectId);
    if (!sendsPings(site)) throw new ConflictException('Turn IndexNow on before sending this address again.');
    const now = new Date();
    const [saved] = await this.db.update(contentIndexPings).set({ state: 'queued', attempts: 0, availableAt: now,
      error: null, responseStatus: null, lease: null, updatedAt: now })
      .where(and(eq(contentIndexPings.id, pingId), eq(contentIndexPings.state, found.ping.state))).returning();
    if (!saved) throw new ConflictException('The submission changed meanwhile. Read it again.');
    return pingView(saved, found.title);
  }

  async claim(): Promise<ClaimedPing | undefined> {
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ ping: contentIndexPings, site: contentSites }).from(contentIndexPings)
        .innerJoin(contentSites, eq(contentSites.projectId, contentIndexPings.projectId))
        .where(and(inArray(contentIndexPings.state, ['queued', 'sending']), lte(contentIndexPings.availableAt, sql`now()`)))
        .orderBy(asc(contentIndexPings.availableAt), asc(contentIndexPings.id)).limit(1)
        .for('update', { of: contentIndexPings, skipLocked: true });
      if (!row) return undefined;
      const now = new Date();
      const [ping] = await tx.update(contentIndexPings).set({ state: 'sending', lease: randomUUID(),
        attempts: sql`${contentIndexPings.attempts} + 1`, availableAt: new Date(now.getTime() + sendingLease),
        updatedAt: now }).where(eq(contentIndexPings.id, row.ping.id)).returning();
      return { ping: ping!, site: row.site };
    });
  }

  async send({ ping, site }: ClaimedPing, signal: AbortSignal) {
    if (!sendsPings(site)) return this.record(ping, { state: 'failed', error: turnedOffMessage });
    const url = new URL(ping.url);
    const keyLocation = indexNowKeyLocation(url.origin, site.indexNowKey);
    const submission = { host: url.hostname, key: site.indexNowKey, keyLocation, urlList: [ping.url] };
    let status: number | null = null;
    try {
      const sent = await submitToIndexNow(submission, { ...endpointOptions(), signal, timeoutMs: requestTimeout });
      status = sent.status;
      const outcome = indexNowOutcome(status, keyLocation);
      if (outcome.accepted) {
        return await this.record(ping, { state: 'sent', responseStatus: status, error: null, sentAt: new Date() });
      }
      if (!outcome.retry) return await this.record(ping, { state: 'failed', responseStatus: status, error: outcome.message });
      await this.later(ping, status, outcome.message!);
    } catch (error) {
      // A shutdown leaves the submission to be claimed again once its lease ends.
      if (signal.aborted) return;
      await this.later(ping, status, reachError(error));
    }
  }

  private async later(ping: PingRow, status: number | null, error: string) {
    const next = nextAttemptAt(ping.attempts);
    if (!next) return this.record(ping, { state: 'failed', responseStatus: status, error });
    await this.record(ping, { state: 'queued', responseStatus: status, error, availableAt: next });
  }

  private async record(ping: PingRow, outcome: Outcome) {
    await this.db.update(contentIndexPings).set({ ...outcome, lease: null, updatedAt: new Date() })
      .where(and(eq(contentIndexPings.id, ping.id), eq(contentIndexPings.lease, ping.lease!)));
  }
}

@Injectable()
export class ContentIndexer implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ClaimedPing>;

  constructor(@Inject(ContentIndexingService) indexing: ContentIndexingService) {
    this.worker = new QueueWorker({
      name: ContentIndexer.name,
      parallel: parallelPings,
      claim: () => indexing.claim(),
      run: (claimed, signal) => indexing.send(claimed, signal),
      lost: 'An IndexNow submission could not be recorded.',
      unavailable: 'The IndexNow queue could not be serviced. It will be checked again.',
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
