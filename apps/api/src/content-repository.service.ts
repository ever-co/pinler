import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, sql } from 'drizzle-orm';
import type { AnyPgColumn } from 'drizzle-orm/pg-core';
import { articlePath, checkedBranch, checkedFolder, checkedRepository, FileRuleError } from './article-file.js';
import { ResearchDatabase } from './database.js';
import type { ContentRepositoryDto } from './dto.js';
import { GitHubAccount } from './github-account.js';
import { GitHubConnectionService } from './github-connection.js';
import { ResearchService, type Page } from './research.service.js';
import { contentArticles, contentRepositories, contentRepositorySyncs, type ContentEvent } from './schema.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
type Reader = Pick<ResearchDatabase['db'], 'select'>;
type RepositoryRow = typeof contentRepositories.$inferSelect;
type SyncRow = typeof contentRepositorySyncs.$inferSelect;

const emptyRepository = { repository: null, branch: null, folder: '', extension: 'md', enabled: false, updatedAt: null };
const noRepositoryMessage = 'Set the repository first.';

export async function repositoryOf(db: Reader, projectId: string) {
  const [row] = await db.select().from(contentRepositories).where(eq(contentRepositories.projectId, projectId));
  return row;
}

function repositoryView(row: RepositoryRow | undefined) {
  if (!row) return emptyRepository;
  const { projectId: _project, createdAt: _created, ...view } = row;
  return view;
}

export function syncView(row: SyncRow, articleTitle: string) {
  const { lease: _lease, projectId: _project, ...view } = row;
  return { ...view, articleTitle };
}

function ruleChecked<T>(check: () => T) {
  try {
    return check();
  } catch (error) {
    if (error instanceof FileRuleError) throw new BadRequestException(error.message);
    throw error;
  }
}

// The branch and pull request a waiting sync saved belong to the repository it was queued for.
function keptInSameRepository(column: AnyPgColumn, repository: string) {
  return sql`case when ${contentRepositorySyncs.repository} = ${repository} then ${column} else null end`;
}

// Queued with the change. A sync brings the repository in line with the article as it is when it runs, so a sync
// still waiting covers the new change too and only moves up.
export async function queueRepositorySync(tx: Transaction, projectId: string, articleId: string, event: ContentEvent,
  slug: string) {
  const repository = await repositoryOf(tx, projectId);
  if (!repository?.enabled) return;
  const path = articlePath(repository.folder, slug, repository.extension);
  const now = new Date();
  const waiting = await tx.update(contentRepositorySyncs)
    .set({ event, path, repository: repository.repository, attempts: 0, error: null, availableAt: now, updatedAt: now,
      branch: keptInSameRepository(contentRepositorySyncs.branch, repository.repository),
      pullRequestNumber: keptInSameRepository(contentRepositorySyncs.pullRequestNumber, repository.repository),
      pullRequestUrl: keptInSameRepository(contentRepositorySyncs.pullRequestUrl, repository.repository) })
    .where(and(eq(contentRepositorySyncs.articleId, articleId), eq(contentRepositorySyncs.state, 'queued')))
    .returning({ id: contentRepositorySyncs.id });
  if (waiting.length) return;
  await tx.insert(contentRepositorySyncs).values({ projectId, articleId, event, path, repository: repository.repository });
}

@Injectable()
export class ContentRepositoryService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(GitHubAccount) private readonly account: GitHubAccount,
    @Inject(GitHubConnectionService) private readonly github: GitHubConnectionService) {}
  private get db() { return this.storage.db; }

  async repository(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    return repositoryView(await repositoryOf(this.db, projectId));
  }

  async save(tenant: string, projectId: string, input: ContentRepositoryDto) {
    await this.research.project(tenant, projectId);
    const current = await repositoryOf(this.db, projectId);
    const changes: Partial<RepositoryRow> = {};
    if (input.repository !== undefined) changes.repository = ruleChecked(() => checkedRepository(input.repository!));
    if (input.branch === null) changes.branch = null;
    if (typeof input.branch === 'string') changes.branch = ruleChecked(() => checkedBranch(input.branch as string));
    if (input.folder !== undefined) changes.folder = ruleChecked(() => checkedFolder(input.folder!));
    if (input.extension !== undefined) changes.extension = input.extension;
    if (input.enabled !== undefined) changes.enabled = input.enabled;
    const repository = changes.repository ?? current?.repository;
    if (!repository) throw new BadRequestException('Enter the repository as owner/name, for example acme/website.');
    const now = new Date();
    const [saved] = await this.db.insert(contentRepositories)
      .values({ projectId, repository, ...changes, updatedAt: now })
      .onConflictDoUpdate({ target: contentRepositories.projectId, set: { ...changes, updatedAt: now } }).returning();
    return repositoryView(saved);
  }

  // Reads the repository the way a sync does, so the person learns before publishing whether it would work.
  async check(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    const settings = await repositoryOf(this.db, projectId);
    if (!settings) throw new ConflictException(noRepositoryMessage);
    const credentials = await this.github.credentials(tenant);
    const base = { repository: settings.repository, login: credentials?.login ?? null, found: false, canPush: false,
      defaultBranch: null as string | null };
    if (!credentials) return { ...base, message: 'Connect GitHub under Workspace providers first.' };
    const found = await this.account.repository(credentials.token, settings.repository);
    if (!found) {
      return { ...base, message: 'GitHub could not find ' + settings.repository + ' with the account ' + credentials.login
        + '. Check the name, and give a private repository\'s token the repo scope.' };
    }
    const result = { ...base, found: true, canPush: found.canPush, defaultBranch: found.defaultBranch };
    if (!found.canPush) {
      return { ...result, message: 'The account ' + credentials.login + ' can read ' + settings.repository
        + ' but cannot push to it. Give it write access, or connect an account that has it.' };
    }
    return { ...result, message: 'Pinler can open pull requests on ' + settings.repository + ' as ' + credentials.login + '.' };
  }

  async syncs(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select({ sync: contentRepositorySyncs, title: contentArticles.title })
      .from(contentRepositorySyncs).innerJoin(contentArticles, eq(contentArticles.id, contentRepositorySyncs.articleId))
      .where(eq(contentRepositorySyncs.projectId, projectId))
      .orderBy(desc(contentRepositorySyncs.createdAt), desc(contentRepositorySyncs.id)).limit(page.limit).offset(page.offset);
    return rows.map(({ sync, title }) => syncView(sync, title));
  }

  // Runs a sync again from a fresh set of attempts, for example once the account can push to the repository.
  async retry(tenant: string, projectId: string, syncId: string) {
    await this.research.project(tenant, projectId);
    const [found] = await this.db.select({ sync: contentRepositorySyncs, title: contentArticles.title })
      .from(contentRepositorySyncs).innerJoin(contentArticles, eq(contentArticles.id, contentRepositorySyncs.articleId))
      .where(and(eq(contentRepositorySyncs.id, syncId), eq(contentRepositorySyncs.projectId, projectId)));
    if (!found) throw new NotFoundException('Repository sync was not found.');
    if (found.sync.state === 'sending') {
      throw new ConflictException('Pinler is updating the repository right now. Read it again in a moment.');
    }
    const settings = await repositoryOf(this.db, projectId);
    if (!settings?.enabled) throw new ConflictException('Turn publishing to GitHub on before sending this again.');
    const sameRepository = settings.repository === found.sync.repository;
    const now = new Date();
    const changes: Partial<typeof contentRepositorySyncs.$inferInsert> = { state: 'queued', attempts: 0, availableAt: now,
      repository: settings.repository, error: null, lease: null, updatedAt: now };
    // The branch and pull request of the repository set before stay with that repository.
    if (!sameRepository) Object.assign(changes, { branch: null, pullRequestNumber: null, pullRequestUrl: null });
    const [saved] = await this.db.update(contentRepositorySyncs).set(changes)
      .where(and(eq(contentRepositorySyncs.id, syncId), eq(contentRepositorySyncs.state, found.sync.state)))
      .returning();
    if (!saved) throw new ConflictException('The sync changed meanwhile. Read it again.');
    return syncView(saved, found.title);
  }
}
