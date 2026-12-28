import { ConflictException, HttpException, Inject, Injectable, NotFoundException,
  type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, eq, lt, sql } from 'drizzle-orm';
import { runWriter, type WriterReply } from '@ever-pinler/providers';
import { UnreadableReply } from './article-prompt.js';
import { ConnectionsService } from './connections.service.js';
import { ContentArticlesService, ToolRefused, toolWritingView } from './content-articles.service.js';
import { ContentPlanService } from './content-plan.service.js';
import { ResearchDatabase } from './database.js';
import type { WriteArticleToolDto } from './dto.js';
import { QueueWorker } from './queue-worker.js';
import { ResearchService } from './research.service.js';
import { contentArticles, contentToolJobs, projects, type ArticleCheck } from './schema.js';
import { toolFromReply, toolPrompt, toolSchema, type ToolBrief } from './tool-prompt.js';

type JobRow = typeof contentToolJobs.$inferSelect;
interface ClaimedJob { job: JobRow; tenant: string }
type Outcome = Pick<JobRow, 'state' | 'error' | 'checks' | 'savedRevision'>;

const toolMaxTokens = 32_000;
const toolTimeout = 15 * 60_000;
const parallelJobs = 3;
const underway: JobRow['state'][] = ['queued', 'running'];
const busy = 'Pinler is already writing a mini-tool for this article. Read the article to follow it, and ask again once '
  + 'it is done or failed.';
const interrupted = 'Writing the mini-tool was interrupted. Check the model usage on your account before asking again.';
const restarted = 'Writing the mini-tool stopped when Pinler restarted. Ask again.';
const unexpected = 'Pinler could not finish this mini-tool. Ask again.';

function failureMessage(error: unknown, stage: 'model' | 'save') {
  if (error instanceof UnreadableReply) return error.message;
  if (error instanceof ToolRefused) return error.message;
  if (error instanceof HttpException) return error.message;
  // Writer plugins report plain sentences a person can act on.
  if (stage === 'model' && error instanceof Error && error.message) return error.message;
  return unexpected;
}

function refusedChecks(error: unknown): ArticleCheck[] {
  if (error instanceof ToolRefused) return error.checks;
  return [];
}

@Injectable()
export class ContentToolWritingService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ContentPlanService) private readonly plan: ContentPlanService,
    @Inject(ConnectionsService) private readonly connections: ConnectionsService,
    @Inject(ContentArticlesService) private readonly articles: ContentArticlesService) {}
  private get db() { return this.storage.db; }

  // Queues the mini-tool of an article. One attempt at a time, so a second request never spends tokens twice.
  async start(tenant: string, projectId: string, articleId: string, input: WriteArticleToolDto) {
    await this.research.project(tenant, projectId);
    const [article] = await this.db.select({ id: contentArticles.id }).from(contentArticles)
      .where(and(eq(contentArticles.projectId, projectId), eq(contentArticles.id, articleId)));
    if (!article) throw new NotFoundException('Article was not found.');
    await this.connections.writerContext(tenant, input.writerId);
    const job = await this.db.transaction(async tx => {
      const [locked] = await tx.select({ revision: contentArticles.revision }).from(contentArticles)
        .where(eq(contentArticles.id, articleId)).for('update');
      const [current] = await tx.select({ state: contentToolJobs.state }).from(contentToolJobs)
        .where(eq(contentToolJobs.articleId, articleId));
      if (current && underway.includes(current.state)) throw new ConflictException(busy);
      const checks: ArticleCheck[] = [];
      const queued = { writerId: input.writerId, description: input.description, height: input.height ?? null,
        revision: locked!.revision, state: 'queued' as const, error: null, checks, savedRevision: null, model: null,
        inputTokens: null, outputTokens: null, requestedAt: new Date(), startedAt: null, finishedAt: null };
      const [row] = await tx.insert(contentToolJobs).values({ projectId, articleId, ...queued })
        .onConflictDoUpdate({ target: contentToolJobs.articleId, set: queued }).returning();
      return row!;
    });
    return toolWritingView(job);
  }

  // A crashed worker may already have spent tokens on the account. Never replay an ambiguous call.
  async failStale() {
    await this.db.update(contentToolJobs).set({ state: 'failed', error: interrupted, finishedAt: new Date() })
      .where(and(eq(contentToolJobs.state, 'running'), lt(contentToolJobs.startedAt, sql`now() - interval '1 hour'`)));
  }

  async claim(): Promise<ClaimedJob | undefined> {
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ job: contentToolJobs, tenant: projects.tenant }).from(contentToolJobs)
        .innerJoin(projects, eq(projects.id, contentToolJobs.projectId)).where(eq(contentToolJobs.state, 'queued'))
        .orderBy(asc(contentToolJobs.requestedAt), asc(contentToolJobs.id)).limit(1)
        .for('update', { of: contentToolJobs, skipLocked: true });
      if (!row) return undefined;
      const [job] = await tx.update(contentToolJobs).set({ state: 'running', startedAt: new Date() })
        .where(eq(contentToolJobs.id, row.job.id)).returning();
      return { job: job!, tenant: row.tenant };
    });
  }

  // The article as it stands when the job runs, with the settings the checks apply.
  private async brief(tenant: string, job: JobRow): Promise<ToolBrief> {
    const project = await this.research.project(tenant, job.projectId);
    const settings = await this.plan.settings(tenant, job.projectId);
    const article = await this.articles.read(tenant, job.projectId, job.articleId);
    return {
      description: job.description,
      article: { title: article.title, markdown: article.markdown, language: article.language },
      project: { name: project.name, domain: project.domain },
      avoid: settings.avoid,
      excludedCompetitors: settings.excludedCompetitors,
    };
  }

  async write({ job, tenant }: ClaimedJob, signal: AbortSignal) {
    let reply: WriterReply | undefined;
    let stage: 'model' | 'save' = 'model';
    try {
      const brief = await this.brief(tenant, job);
      const context = await this.connections.writerContext(tenant, job.writerId);
      const deadline = AbortSignal.any([signal, AbortSignal.timeout(toolTimeout)]);
      reply = await runWriter(job.writerId, { messages: toolPrompt(brief), maxTokens: toolMaxTokens, schema: toolSchema,
        signal: deadline }, context);
      stage = 'save';
      const tool = toolFromReply(reply.text, job.height);
      const article = await this.articles.saveWrittenTool(tenant, job.projectId, job.articleId, job.revision, tool);
      await this.finish(job, { state: 'done', error: null, checks: [], savedRevision: article.revision }, reply);
    } catch (error) {
      let message = failureMessage(error, stage);
      if (signal.aborted) message = restarted;
      await this.finish(job, { state: 'failed', error: message, checks: refusedChecks(error), savedRevision: null }, reply);
    }
  }

  private async finish(job: JobRow, outcome: Outcome, reply: WriterReply | undefined) {
    await this.db.update(contentToolJobs).set({ ...outcome, finishedAt: new Date(), model: reply?.model ?? null,
      inputTokens: reply?.inputTokens ?? null, outputTokens: reply?.outputTokens ?? null })
      .where(eq(contentToolJobs.id, job.id));
  }
}

@Injectable()
export class ContentToolWriter implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ClaimedJob>;

  constructor(@Inject(ContentToolWritingService) writing: ContentToolWritingService) {
    this.worker = new QueueWorker({
      name: ContentToolWriter.name,
      parallel: parallelJobs,
      prepare: () => writing.failStale(),
      claim: () => writing.claim(),
      run: (claimed, signal) => writing.write(claimed, signal),
      lost: 'A mini-tool writing job could not be recorded.',
      unavailable: 'The mini-tool writing queue could not be serviced. It will be checked again.',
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
