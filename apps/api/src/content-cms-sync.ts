import { randomUUID } from 'node:crypto';
import { Inject, Injectable, type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, eq, gt, inArray, lte, ne, notExists, sql } from 'drizzle-orm';
import { alias } from 'drizzle-orm/pg-core';
import { articleHtml, CmsError, type CmsClient, type CmsCover, type CmsPost, type CmsSaved } from '@ever-pinler/providers';
import { lockClaim } from './claim-lock.js';
import { cmsClient, cmsRemovedMessage, ContentCmsService, type ConnectionRow } from './content-cms.service.js';
import { ResearchDatabase } from './database.js';
import { projectNofollowRule } from './external-links.js';
import { QueueWorker } from './queue-worker.js';
import { nextAttemptAt, sendingLease } from './retry-schedule.js';
import { contentArticles, contentArticleVersions, contentCmsConnections, contentCmsPosts, contentCmsSyncs,
  projects, type ArticleCover } from './schema.js';

type SyncRow = typeof contentCmsSyncs.$inferSelect;
type PostRow = typeof contentCmsPosts.$inferSelect;
type Outcome = Partial<Pick<SyncRow, 'state' | 'availableAt' | 'error' | 'sentAt' | 'remoteId' | 'remoteUrl' | 'revision'>>;
interface ClaimedSync { sync: SyncRow; connection: ConnectionRow; tenant: string }

const turnedOffMessage = 'The connection was turned off. Turn it on and send this again.';

// WordPress embeds a video address on its own line itself, and may strip a player an author account cannot post.
function videoForm(connection: ConnectionRow) {
  if (connection.kind === 'wordpress') return 'address';
  return 'player';
}

function cmsCover(cover: ArticleCover | null): CmsCover | null {
  if (!cover) return null;
  return { url: cover.url, alt: cover.alt, credit: cover.credit };
}

// The post Pinler made for the article. While Pinler was creating one, the post at the slug is the one the site made
// without answering in time.
function postId(kept: PostRow | undefined, atSlug: CmsSaved | null) {
  if (!kept) return null;
  const wasCreating = kept.remoteId === null;
  if (wasCreating && atSlug) return atSlug.id;
  return kept.remoteId;
}

// Brings one post on a connected site in line with one article: the live version while the article is published, a
// draft once it is taken down. Pinler only edits posts it created, so a post someone wrote by hand stays as it is.
@Injectable()
export class ContentCmsSyncService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ContentCmsService) private readonly connections: ContentCmsService) {}
  private get db() { return this.storage.db; }

  async claim(): Promise<ClaimedSync | undefined> {
    const other = alias(contentCmsSyncs, 'other_cms_sync');
    // Another sync of the same article for the same site holding a live lease edits the same post: wait for it.
    const busy = this.db.select({ id: other.id }).from(other).where(and(eq(other.articleId, contentCmsSyncs.articleId),
      eq(other.connectionId, contentCmsSyncs.connectionId), ne(other.id, contentCmsSyncs.id), eq(other.state, 'sending'),
      gt(other.availableAt, sql`now()`)));
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ sync: contentCmsSyncs, connection: contentCmsConnections, tenant: projects.tenant })
        .from(contentCmsSyncs)
        .innerJoin(contentCmsConnections, eq(contentCmsConnections.id, contentCmsSyncs.connectionId))
        .innerJoin(projects, eq(projects.id, contentCmsConnections.projectId))
        .where(and(inArray(contentCmsSyncs.state, ['queued', 'sending']), lte(contentCmsSyncs.availableAt, sql`now()`),
          notExists(busy)))
        .orderBy(asc(contentCmsSyncs.availableAt), asc(contentCmsSyncs.id)).limit(1)
        .for('update', { of: contentCmsSyncs, skipLocked: true });
      if (!row) return undefined;
      // Another replica may be claiming a sync of the same post in a transaction the query above could not see.
      await lockClaim(tx, 'content-cms-sync', row.sync.connectionId + ':' + row.sync.articleId);
      const [held] = await tx.select({ id: contentCmsSyncs.id }).from(contentCmsSyncs)
        .where(and(eq(contentCmsSyncs.articleId, row.sync.articleId), eq(contentCmsSyncs.connectionId, row.sync.connectionId),
          ne(contentCmsSyncs.id, row.sync.id), eq(contentCmsSyncs.state, 'sending'), gt(contentCmsSyncs.availableAt, sql`now()`)));
      if (held) return undefined;
      const now = new Date();
      const [sync] = await tx.update(contentCmsSyncs).set({ state: 'sending', lease: randomUUID(),
        attempts: sql`${contentCmsSyncs.attempts} + 1`, availableAt: new Date(now.getTime() + sendingLease),
        updatedAt: now }).where(eq(contentCmsSyncs.id, row.sync.id)).returning();
      return { sync: sync!, connection: row.connection, tenant: row.tenant };
    });
  }

  async send({ sync, connection, tenant }: ClaimedSync, signal: AbortSignal) {
    if (connection.removedAt) return this.record(sync, { state: 'failed', error: cmsRemovedMessage });
    if (!connection.enabled) return this.record(sync, { state: 'failed', error: turnedOffMessage });
    try {
      const outcome = await this.reconcile(sync, connection, tenant, signal);
      await this.record(sync, { ...outcome, error: null, sentAt: new Date() });
    } catch (error) {
      // A shutdown leaves the sync to be claimed again once its lease ends.
      if (signal.aborted) return;
      const refused = error instanceof CmsError && !error.retry;
      if (refused) return this.record(sync, { state: 'failed', error: error.message });
      let message = 'The site could not be reached.';
      if (error instanceof CmsError) message = error.message;
      await this.later(sync, message);
    }
  }

  private async reconcile(sync: SyncRow, connection: ConnectionRow, tenant: string, signal: AbortSignal): Promise<Outcome> {
    const client = cmsClient(connection, this.connections.credentials(connection, tenant), signal);
    const [kept] = await this.db.select().from(contentCmsPosts).where(and(eq(contentCmsPosts.connectionId, connection.id),
      eq(contentCmsPosts.articleId, sync.articleId)));
    const version = await this.liveVersion(sync.articleId);
    if (!version) return this.takeDown(client, sync, kept);
    const nofollow = await projectNofollowRule(this.db, connection.projectId);
    const videos = videoForm(connection);
    const html = articleHtml(version.markdown, { nofollow, videos, tool: version.tool });
    const post: CmsPost = { title: version.title, slug: version.slug, html,
      excerpt: version.metaDescription, status: connection.publishAs, cover: cmsCover(version.cover) };
    const taken = await client.findBySlug(post.slug);
    const remoteId = postId(kept, taken);
    const someoneElses = taken !== null && taken.id !== remoteId;
    if (someoneElses) {
      throw new CmsError('A post with the slug ' + post.slug + ' already exists on ' + connection.siteUrl + '. Pinler '
        + 'only edits posts it created: change the slug in Pinler or remove that post, then send this again.', false);
    }
    let saved: CmsSaved | null = null;
    if (remoteId !== null) saved = await client.update(remoteId, post);
    if (!saved) {
      await this.creating(connection.id, sync.articleId);
      saved = await client.create(post);
    }
    await this.keep(connection.id, sync.articleId, saved);
    return { state: 'sent', revision: version.revision, remoteId: saved.id, remoteUrl: saved.url };
  }

  // An article taken down leaves its post on the site as a draft. Nothing is deleted.
  private async takeDown(client: CmsClient, sync: SyncRow, kept: PostRow | undefined): Promise<Outcome> {
    const unchanged: Outcome = { state: 'unchanged', revision: null };
    if (!kept) return unchanged;
    let atSlug: CmsSaved | null = null;
    const wasCreating = kept.remoteId === null;
    if (wasCreating) atSlug = await client.findBySlug(await this.articleSlug(sync.articleId));
    const remoteId = postId(kept, atSlug);
    if (remoteId === null) return unchanged;
    if (atSlug) await this.keep(sync.connectionId, sync.articleId, atSlug);
    const drafted = await client.draft(remoteId);
    if (!drafted) return unchanged;
    let remoteUrl = kept.remoteUrl;
    if (atSlug) remoteUrl = atSlug.url;
    return { state: 'sent', revision: null, remoteId, remoteUrl };
  }

  private async articleSlug(articleId: string) {
    const [row] = await this.db.select({ slug: contentArticles.slug }).from(contentArticles)
      .where(eq(contentArticles.id, articleId));
    return row!.slug;
  }

  // Saved before the post is created, so a post the site made without answering is taken up on the next attempt.
  private async creating(connectionId: string, articleId: string) {
    const now = new Date();
    await this.db.insert(contentCmsPosts).values({ connectionId, articleId, remoteId: null, remoteUrl: null })
      .onConflictDoUpdate({ target: [contentCmsPosts.connectionId, contentCmsPosts.articleId],
        set: { remoteId: null, remoteUrl: null, updatedAt: now } });
  }

  private async liveVersion(articleId: string) {
    const [row] = await this.db.select({ version: contentArticleVersions }).from(contentArticles)
      .innerJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
        eq(contentArticleVersions.revision, contentArticles.publishedRevision)))
      .where(eq(contentArticles.id, articleId));
    return row?.version ?? null;
  }

  private async keep(connectionId: string, articleId: string, saved: CmsSaved) {
    const now = new Date();
    await this.db.insert(contentCmsPosts).values({ connectionId, articleId, remoteId: saved.id, remoteUrl: saved.url })
      .onConflictDoUpdate({ target: [contentCmsPosts.connectionId, contentCmsPosts.articleId],
        set: { remoteId: saved.id, remoteUrl: saved.url, updatedAt: now } });
  }

  private async later(sync: SyncRow, error: string) {
    const next = nextAttemptAt(sync.attempts);
    if (!next) return this.record(sync, { state: 'failed', error });
    await this.record(sync, { state: 'queued', error, availableAt: next });
  }

  private async record(sync: SyncRow, outcome: Outcome) {
    await this.db.update(contentCmsSyncs).set({ ...outcome, lease: null, updatedAt: new Date() })
      .where(and(eq(contentCmsSyncs.id, sync.id), eq(contentCmsSyncs.lease, sync.lease!)));
  }
}

@Injectable()
export class ContentCmsPublisher implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ClaimedSync>;

  constructor(@Inject(ContentCmsSyncService) syncs: ContentCmsSyncService) {
    this.worker = new QueueWorker({
      name: ContentCmsPublisher.name,
      parallel: 2,
      claim: () => syncs.claim(),
      run: (claimed, signal) => syncs.send(claimed, signal),
      lost: 'A CMS sync could not be recorded.',
      unavailable: 'The CMS sync queue could not be serviced. It will be checked again.',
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
