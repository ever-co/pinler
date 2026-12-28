import { randomUUID } from 'node:crypto';
import { Inject, Injectable, type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, desc, eq, gt, inArray, isNotNull, lte, ne, notExists, sql } from 'drizzle-orm';
import { alias } from 'drizzle-orm/pg-core';
import { articleFile, articlePath, gitBlobSha, syncBranch, writtenDate, type ArticleFileFields } from './article-file.js';
import { lockClaim } from './claim-lock.js';
import { repositoryOf } from './content-repository.service.js';
import { siteArticleUrl, siteOf } from './content-site.service.js';
import { ResearchDatabase } from './database.js';
import { GitHubAccount, GitHubStepError } from './github-account.js';
import { GitHubConnectionService } from './github-connection.js';
import { QueueWorker } from './queue-worker.js';
import { nextAttemptAt, sendingLease } from './retry-schedule.js';
import { contentArticles, contentArticleVersions, contentRepositoryFiles, contentRepositorySyncs, projects,
  type ArticleExtension } from './schema.js';

type SyncRow = typeof contentRepositorySyncs.$inferSelect;
type Outcome = Partial<Pick<SyncRow, 'state' | 'availableAt' | 'error' | 'sentAt' | 'branch' | 'path' | 'previousPath'
  | 'pullRequestNumber' | 'pullRequestUrl' | 'revision'>>;
interface ClaimedSync { sync: SyncRow; tenant: string }
interface Wanted { path: string; content: string | null }
interface Change extends Wanted { sha: string | null }
interface Owners { ours: Set<string>; others: Set<string> }

const turnedOffMessage = 'Publishing to GitHub was turned off. Turn it on and send this again.';
const movedMessage = 'The repository changed in the settings. Send this again to publish to the new one.';

// A step Pinler stops at until the person changes something. Retrying it on a schedule would change nothing.
class SyncStop extends Error {}

// Brings a project's GitHub repository in line with one article: the published version at its path, nothing at the
// paths Pinler wrote before. Every step can run again, so a crash or a retry never opens a second pull request.
@Injectable()
export class ContentRepositorySyncService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(GitHubAccount) private readonly account: GitHubAccount,
    @Inject(GitHubConnectionService) private readonly github: GitHubConnectionService) {}
  private get db() { return this.storage.db; }

  async claim(): Promise<ClaimedSync | undefined> {
    const other = alias(contentRepositorySyncs, 'other_sync');
    // Another sync of the same article holding a live lease writes to the same files: wait for it.
    const busy = this.db.select({ id: other.id }).from(other).where(and(eq(other.articleId, contentRepositorySyncs.articleId),
      ne(other.id, contentRepositorySyncs.id), eq(other.state, 'sending'), gt(other.availableAt, sql`now()`)));
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ sync: contentRepositorySyncs, tenant: projects.tenant }).from(contentRepositorySyncs)
        .innerJoin(projects, eq(projects.id, contentRepositorySyncs.projectId))
        .where(and(inArray(contentRepositorySyncs.state, ['queued', 'sending']),
          lte(contentRepositorySyncs.availableAt, sql`now()`), notExists(busy)))
        .orderBy(asc(contentRepositorySyncs.availableAt), asc(contentRepositorySyncs.id)).limit(1)
        .for('update', { of: contentRepositorySyncs, skipLocked: true });
      if (!row) return undefined;
      // Another replica may be claiming a sync of the same article in a transaction the query above could not see.
      await lockClaim(tx, 'content-repository-sync', row.sync.articleId);
      const [held] = await tx.select({ id: contentRepositorySyncs.id }).from(contentRepositorySyncs)
        .where(and(eq(contentRepositorySyncs.articleId, row.sync.articleId), ne(contentRepositorySyncs.id, row.sync.id),
          eq(contentRepositorySyncs.state, 'sending'), gt(contentRepositorySyncs.availableAt, sql`now()`)));
      if (held) return undefined;
      const now = new Date();
      const [sync] = await tx.update(contentRepositorySyncs).set({ state: 'sending', lease: randomUUID(),
        attempts: sql`${contentRepositorySyncs.attempts} + 1`, availableAt: new Date(now.getTime() + sendingLease),
        updatedAt: now }).where(eq(contentRepositorySyncs.id, row.sync.id)).returning();
      return { sync: sync!, tenant: row.tenant };
    });
  }

  async send({ sync, tenant }: ClaimedSync, signal: AbortSignal) {
    try {
      await this.sync(sync, tenant);
    } catch (error) {
      // A shutdown leaves the sync to be claimed again once its lease ends.
      if (signal.aborted) return;
      if (error instanceof SyncStop) return this.record(sync, { state: 'failed', error: error.message });
      if (error instanceof GitHubStepError && !error.retry) return this.record(sync, { state: 'failed', error: error.message });
      let message = 'GitHub could not be reached.';
      if (error instanceof GitHubStepError) message = error.message;
      await this.later(sync, message);
    }
  }

  private async sync(sync: SyncRow, tenant: string) {
    const settings = await repositoryOf(this.db, sync.projectId);
    if (!settings?.enabled) throw new SyncStop(turnedOffMessage);
    if (settings.repository !== sync.repository) throw new SyncStop(movedMessage);
    const credentials = await this.github.credentials(tenant);
    if (!credentials) throw new SyncStop('Connect GitHub under Workspace providers, then send this again.');
    const { token } = credentials;
    const found = await this.account.repository(token, settings.repository);
    if (!found) throw new SyncStop('GitHub could not find ' + settings.repository + ' with the account ' + credentials.login + '.');
    if (!found.canPush) throw new SyncStop('The account ' + credentials.login + ' cannot push to ' + settings.repository + '.');
    const base = settings.branch ?? found.defaultBranch;
    const wanted = await this.wanted(sync, settings);
    const owners = await this.pinlerFiles(sync, wanted.files.map(file => file.path));
    if (wanted.current) {
      const earlier = await this.liveFile(token, sync.repository, base, wanted.files, owners.ours);
      wanted.current.content = this.content(wanted.fields!, settings.extension, earlier, owners.ours);
    }
    const joined = await this.joinedBranch(sync, token, base);
    if (!joined) {
      const changes = await this.changes(token, sync.repository, base, wanted.files, owners);
      if (!changes.length) return this.record(sync, { state: 'unchanged', error: null, sentAt: new Date(), ...wanted.outcome });
    }
    const branch = joined ?? this.newBranch(sync, wanted.slug);
    await this.saveBranch(sync, branch);
    const head = await this.account.branchHead(token, sync.repository, base);
    await this.account.ensureBranch(token, sync.repository, branch, head, base);
    const changes = await this.changes(token, sync.repository, branch, wanted.files, owners);
    for (const change of changes) await this.apply(token, sync, branch, change, wanted.title);
    const removed = changes.find(change => change.content === null)?.path ?? null;
    const owner = sync.repository.split('/')[0]!;
    let pull = await this.account.findPull(token, sync.repository, owner + ':' + branch);
    if (!pull) {
      pull = await this.account.openPull(token, sync.repository, { title: wanted.pullTitle, body: wanted.pullBody,
        head: branch, base }, false);
    }
    // An open pull request that now takes the article down, or back up, says so in its title.
    const renamed = pull.title !== undefined && pull.title !== wanted.pullTitle;
    if (renamed) await this.account.retitlePull(token, sync.repository, pull.number, wanted.pullTitle);
    await this.record(sync, { state: 'opened', error: null, sentAt: new Date(), pullRequestNumber: pull.number,
      pullRequestUrl: pull.url, ...wanted.outcome, previousPath: removed });
  }

  // The branch this sync writes to: the one it saved while the pull request there is still open on the current base,
  // else the article's open pull request. A branch whose pull request was merged or closed is never written to again.
  // A saved branch with no pull request yet, left by an attempt that stopped halfway, is taken up again.
  private async joinedBranch(sync: SyncRow, token: string, base: string) {
    const other = await this.openPullBranch(sync, token, base);
    if (sync.branch === null) return other;
    const own = await this.pullOnBranch(token, sync.repository, sync.branch);
    if (own === null) return other ?? sync.branch;
    const joinable = own.open && own.base === base;
    if (joinable) return sync.branch;
    return other;
  }

  private async pullOnBranch(token: string, repository: string, branch: string) {
    const owner = repository.split('/')[0]!;
    const pull = await this.account.findPull(token, repository, owner + ':' + branch);
    if (!pull) return null;
    return this.account.pullState(token, repository, pull.number);
  }

  // A sync's first branch is named after it, so a second worker that claims it writes to the same branch. A sync sent
  // again after its pull request was merged takes a name of its own, since the merged branch may still exist.
  private newBranch(sync: SyncRow, slug: string) {
    if (sync.branch === null) return syncBranch(slug, sync.id);
    return syncBranch(slug, sync.lease!);
  }

  // The files the repository should hold for this article now.
  private async wanted(sync: SyncRow, settings: NonNullable<Awaited<ReturnType<typeof repositoryOf>>>) {
    const [row] = await this.db.select({ article: contentArticles, version: contentArticleVersions }).from(contentArticles)
      .leftJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
        eq(contentArticleVersions.revision, contentArticles.publishedRevision)))
      .where(eq(contentArticles.id, sync.articleId));
    const article = row!.article;
    const version = row!.version;
    const written = await this.db.selectDistinct({ path: contentRepositoryFiles.path }).from(contentRepositoryFiles)
      .where(and(eq(contentRepositoryFiles.articleId, sync.articleId), eq(contentRepositoryFiles.repository, sync.repository)));
    const files: Wanted[] = [];
    let current: Wanted | null = null;
    if (version) {
      const path = articlePath(settings.folder, version.slug, settings.extension);
      current = { path, content: null };
      files.push(current);
    }
    for (const { path } of written) {
      const stale = path !== current?.path;
      if (stale) files.push({ path, content: null });
    }
    let fields: Omit<ArticleFileFields, 'date' | 'updated'> & { publishedAt: string } | null = null;
    if (version) {
      const site = await siteOf(this.db, sync.projectId);
      const publishedAt = (article.publishedAt ?? new Date()).toISOString();
      fields = { title: version.title, description: version.metaDescription, slug: version.slug, language: article.language,
        url: siteArticleUrl(site, version.slug), cover: version.cover, markdown: version.markdown, tool: version.tool,
        publishedAt };
    }
    const slug = version?.slug ?? article.slug;
    let pullTitle = 'Remove "' + article.title + '"';
    if (version) pullTitle = 'Publish "' + version.title + '"';
    const pullBody = 'Pinler opened this pull request for the article "' + article.title + '". Merging it updates the '
      + 'site. A later change to the article updates this pull request while it is open.';
    const outcome: Outcome = { path: current?.path ?? sync.path, previousPath: null, revision: version?.revision ?? null };
    return { files, slug, title: article.title, pullTitle, pullBody, outcome, current, fields };
  }

  // The file this article has on the base branch: at its current path, else at a path it left when its slug changed.
  private async liveFile(token: string, repository: string, base: string, files: Wanted[], ours: Set<string>) {
    for (const file of files) {
      const found = await this.account.readFile(token, repository, file.path, base);
      const ourFile = found !== null && ours.has(found.sha);
      if (ourFile) return found;
    }
    return null;
  }

  // A file Pinler wrote earlier keeps its date, so republishing leaves the article in its place on the site.
  private content(fields: Omit<ArticleFileFields, 'date' | 'updated'> & { publishedAt: string },
    extension: ArticleExtension, earlier: { sha: string; content: string | null } | null, ours: Set<string>) {
    const { publishedAt, ...rest } = fields;
    let date = publishedAt;
    let updated: string | null = null;
    let earlierDate: string | null = null;
    const ourFile = earlier !== null && ours.has(earlier.sha);
    if (ourFile) earlierDate = writtenDate(earlier.content);
    const keepsDate = earlierDate !== null && earlierDate !== publishedAt;
    if (keepsDate) {
      date = earlierDate!;
      updated = publishedAt;
    }
    return articleFile({ ...rest, date, updated }, extension);
  }

  // Every blob Pinler wrote at these paths, split between this article's and other articles'. A slug an article gave
  // up can go to another one, so a file at the same path is not this article's just because Pinler wrote it.
  private async pinlerFiles(sync: SyncRow, paths: string[]): Promise<Owners> {
    const owners: Owners = { ours: new Set(), others: new Set() };
    if (!paths.length) return owners;
    const rows = await this.db.select({ sha: contentRepositoryFiles.sha, articleId: contentRepositoryFiles.articleId })
      .from(contentRepositoryFiles)
      .where(and(eq(contentRepositoryFiles.projectId, sync.projectId), eq(contentRepositoryFiles.repository, sync.repository),
        inArray(contentRepositoryFiles.path, paths)));
    for (const row of rows) {
      if (row.articleId === sync.articleId) owners.ours.add(row.sha);
      else owners.others.add(row.sha);
    }
    return owners;
  }

  // The branch of the article's pull request that is still open on the current base, which a new change joins.
  private async openPullBranch(sync: SyncRow, token: string, base: string) {
    const [last] = await this.db.select({ number: contentRepositorySyncs.pullRequestNumber }).from(contentRepositorySyncs)
      .where(and(eq(contentRepositorySyncs.articleId, sync.articleId), eq(contentRepositorySyncs.repository, sync.repository),
        isNotNull(contentRepositorySyncs.pullRequestNumber), ne(contentRepositorySyncs.id, sync.id)))
      .orderBy(desc(contentRepositorySyncs.sentAt)).limit(1);
    if (!last?.number) return null;
    const pull = await this.account.pullState(token, sync.repository, last.number);
    const joinable = pull.open && pull.base === base;
    if (!joinable) return null;
    return pull.branch;
  }

  private async changes(token: string, repository: string, ref: string, files: Wanted[], owners: Owners) {
    const changes: Change[] = [];
    for (const file of files) {
      const existing = await this.account.readFile(token, repository, file.path, ref);
      let target: string | null = null;
      if (file.content !== null) target = gitBlobSha(file.content);
      const same = existing?.sha === target;
      const absentAndUnwanted = !existing && file.content === null;
      if (same || absentAndUnwanted) continue;
      const ours = existing !== null && owners.ours.has(existing.sha);
      const anotherArticles = existing !== null && !ours && owners.others.has(existing.sha);
      const removing = file.content === null;
      // The path this article left now holds another article: that file stays.
      if (anotherArticles && removing) continue;
      if (anotherArticles) {
        throw new SyncStop(file.path + ' in ' + repository + ' holds another article Pinler published. Give this article '
          + 'another slug, or take the other article down first, then send this again.');
      }
      const someoneElses = existing !== null && !ours;
      if (someoneElses) {
        throw new SyncStop(file.path + ' in ' + repository + ' was changed outside Pinler. Bring that change into the '
          + 'article in Pinler or remove the file, then send this again.');
      }
      changes.push({ ...file, sha: existing?.sha ?? null });
    }
    return changes;
  }

  private async apply(token: string, sync: SyncRow, branch: string, change: Change, title: string) {
    if (change.content === null) {
      await this.account.deleteFile(token, sync.repository, change.path, { branch, sha: change.sha!,
        message: 'Remove "' + title + '"' });
      return;
    }
    // Saved before the write, so a write GitHub took without answering still counts as Pinler's on the next attempt.
    await this.db.insert(contentRepositoryFiles).values({ projectId: sync.projectId, articleId: sync.articleId,
      repository: sync.repository, path: change.path, sha: gitBlobSha(change.content) }).onConflictDoNothing();
    const write: { branch: string; content: string; message: string; sha?: string } = { branch, content: change.content,
      message: 'Publish "' + title + '"' };
    if (change.sha) write.sha = change.sha;
    await this.account.writeFile(token, sync.repository, change.path, write);
  }

  private async saveBranch(sync: SyncRow, branch: string) {
    if (sync.branch === branch) return;
    await this.db.update(contentRepositorySyncs).set({ branch, updatedAt: new Date() })
      .where(and(eq(contentRepositorySyncs.id, sync.id), eq(contentRepositorySyncs.lease, sync.lease!)));
    sync.branch = branch;
  }

  private async later(sync: SyncRow, error: string) {
    const next = nextAttemptAt(sync.attempts);
    if (!next) return this.record(sync, { state: 'failed', error });
    await this.record(sync, { state: 'queued', error, availableAt: next });
  }

  private async record(sync: SyncRow, outcome: Outcome) {
    await this.db.update(contentRepositorySyncs).set({ ...outcome, lease: null, updatedAt: new Date() })
      .where(and(eq(contentRepositorySyncs.id, sync.id), eq(contentRepositorySyncs.lease, sync.lease!)));
  }
}

@Injectable()
export class ContentRepositoryPublisher implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ClaimedSync>;

  constructor(@Inject(ContentRepositorySyncService) syncs: ContentRepositorySyncService) {
    this.worker = new QueueWorker({
      name: ContentRepositoryPublisher.name,
      parallel: 1,
      claim: () => syncs.claim(),
      run: (claimed, signal) => syncs.send(claimed, signal),
      lost: 'A repository sync could not be recorded.',
      unavailable: 'The repository sync queue could not be serviced. It will be checked again.',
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
