import { ConflictException, HttpException, Inject, Injectable, NotFoundException,
  type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, eq, lt, sql } from 'drizzle-orm';
import { readStory, runWriter, StoryReadError, type WriterReply } from '@ever-pinler/providers';
import { articlePrompt, articleSchema, draftFromReply, UnreadableReply, type StoryBrief,
  type VideoBrief } from './article-prompt.js';
import { ConnectionsService } from './connections.service.js';
import { ContentArticlesService } from './content-articles.service.js';
import { ResearchDatabase } from './database.js';
import { standInPages } from './page-stand-in.js';
import { QueueWorker } from './queue-worker.js';
import { ResearchService } from './research.service.js';
import { contentHeadlines, contentWritingJobs, projects, type HeadlineSource, type Observation } from './schema.js';

type JobRow = typeof contentWritingJobs.$inferSelect;
interface ClaimedJob { job: JobRow; tenant: string }

const writingMaxTokens = 32_000;
const writingTimeout = 15 * 60_000;
const parallelJobs = 3;
const interrupted = 'Writing was interrupted. Check the model usage on your account before asking again.';
const restarted = 'Writing stopped when Pinler restarted. Ask again.';
const unexpected = 'Pinler could not finish this article. Try again.';
const videoGone = 'Pinler no longer has what this video says. Read the video again and plan a new headline from it.';

interface SourceMaterial {
  story?: StoryBrief;
  video?: VideoBrief;
}

export function writingJobView(row: JobRow) {
  const { projectId: _, ...job } = row;
  return job;
}

function failureMessage(error: unknown, stage: 'model' | 'save') {
  if (error instanceof UnreadableReply) return error.message;
  if (error instanceof StoryReadError) return error.message;
  if (error instanceof HttpException) return error.message;
  // Writer plugins report plain sentences a person can act on.
  if (stage === 'model' && error instanceof Error && error.message) return error.message;
  return unexpected;
}

// Read again on every attempt, so the article follows the story as its publisher shows it now.
async function storyFor(source: HeadlineSource, signal: AbortSignal): Promise<StoryBrief> {
  const fetchResource = standInPages('PINLER_STORY_FETCH_ORIGIN');
  const page = await readStory(source.url, { fetchResource, signal });
  return { url: source.url, publisher: source.publisher, publishedAt: source.publishedAt, text: page.text };
}

@Injectable()
export class ContentWritingService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ConnectionsService) private readonly connections: ConnectionsService,
    @Inject(ContentArticlesService) private readonly articles: ContentArticlesService) {}
  private get db() { return this.storage.db; }

  // A video reading is metered, so the writer uses the one the headline was planned from instead of reading again.
  private async videoFor(tenant: string, projectId: string, source: HeadlineSource): Promise<VideoBrief> {
    const run = await this.research.getRun(tenant, projectId, source.runId);
    const observations: Observation[] = Array.isArray(run.observations) ? run.observations : [];
    const reading = observations.find(observation => observation.kind === 'video-transcript');
    const said = reading?.details?.text;
    if (typeof said !== 'string' || !said.trim()) throw new ConflictException(videoGone);
    return { url: source.url, channel: source.publisher, text: said, truncated: reading?.details?.truncated === true };
  }

  private async materialFor(tenant: string, projectId: string, source: HeadlineSource | null,
    signal: AbortSignal): Promise<SourceMaterial> {
    if (!source) return {};
    if (source.kind === 'video') return { video: await this.videoFor(tenant, projectId, source) };
    return { story: await storyFor(source, signal) };
  }

  writers(tenant: string) {
    return this.connections.writers(tenant);
  }

  // Queues the article of a scheduled headline. Asking again while it is being written changes nothing.
  async start(tenant: string, projectId: string, headlineId: string, writerId: string) {
    await this.research.project(tenant, projectId);
    await this.connections.writerContext(tenant, writerId);
    const job = await this.db.transaction(async tx => {
      const [headline] = await tx.select().from(contentHeadlines).where(and(eq(contentHeadlines.projectId, projectId),
        eq(contentHeadlines.id, headlineId))).for('update');
      if (!headline) throw new NotFoundException('Headline was not found.');
      if (headline.state === 'writing') {
        const [current] = await tx.select().from(contentWritingJobs).where(eq(contentWritingJobs.headlineId, headlineId));
        if (current) return current;
      }
      if (headline.state !== 'scheduled') {
        throw new ConflictException('Only a scheduled headline can be written. This one is ' + headline.state + '.');
      }
      await tx.update(contentHeadlines).set({ state: 'writing', updatedAt: new Date() })
        .where(eq(contentHeadlines.id, headlineId));
      const queued = { writerId, state: 'queued' as const, error: null, articleId: null, model: null, inputTokens: null,
        outputTokens: null, requestedAt: new Date(), startedAt: null, finishedAt: null };
      const [row] = await tx.insert(contentWritingJobs).values({ projectId, headlineId, ...queued })
        .onConflictDoUpdate({ target: contentWritingJobs.headlineId, set: queued }).returning();
      return row!;
    });
    return writingJobView(job);
  }

  async status(tenant: string, projectId: string, headlineId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(contentWritingJobs).where(and(eq(contentWritingJobs.projectId, projectId),
      eq(contentWritingJobs.headlineId, headlineId)));
    if (!row) throw new NotFoundException('Pinler was not asked to write this headline.');
    return writingJobView(row);
  }

  // A crashed worker may already have spent tokens on the account. Never replay an ambiguous call.
  async failStale() {
    const stale = await this.db.update(contentWritingJobs).set({ state: 'failed', error: interrupted, finishedAt: new Date() })
      .where(and(eq(contentWritingJobs.state, 'running'), lt(contentWritingJobs.startedAt, sql`now() - interval '1 hour'`)))
      .returning();
    for (const job of stale) await this.reopen(job.headlineId);
  }

  async claim(): Promise<ClaimedJob | undefined> {
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ job: contentWritingJobs, tenant: projects.tenant }).from(contentWritingJobs)
        .innerJoin(projects, eq(projects.id, contentWritingJobs.projectId)).where(eq(contentWritingJobs.state, 'queued'))
        .orderBy(asc(contentWritingJobs.requestedAt), asc(contentWritingJobs.id)).limit(1)
        .for('update', { of: contentWritingJobs, skipLocked: true });
      if (!row) return undefined;
      const [job] = await tx.update(contentWritingJobs).set({ state: 'running', startedAt: new Date() })
        .where(eq(contentWritingJobs.id, row.job.id)).returning();
      return { job: job!, tenant: row.tenant };
    });
  }

  async write({ job, tenant }: ClaimedJob, signal: AbortSignal) {
    let reply: WriterReply | undefined;
    let stage: 'model' | 'save' = 'model';
    try {
      const brief = await this.articles.brief(tenant, job.projectId, job.headlineId);
      const context = await this.connections.writerContext(tenant, job.writerId);
      const deadline = AbortSignal.any([signal, AbortSignal.timeout(writingTimeout)]);
      const source = brief.headline.source;
      const material = await this.materialFor(tenant, job.projectId, source, deadline);
      reply = await runWriter(job.writerId, { messages: articlePrompt({ ...brief, ...material }), maxTokens: writingMaxTokens,
        schema: articleSchema, signal: deadline }, context);
      stage = 'save';
      const draft = draftFromReply(reply.text);
      const sources: string[] = [];
      if (source) sources.push(source.url);
      const article = await this.articles.submit(tenant, job.projectId, job.headlineId, { ...draft, sources }, 'pinler');
      await this.finish(job, { state: 'done', articleId: article.id, error: null }, reply);
    } catch (error) {
      let message = failureMessage(error, stage);
      if (signal.aborted) message = restarted;
      await this.finish(job, { state: 'failed', error: message }, reply);
      await this.reopen(job.headlineId);
    }
  }

  private async finish(job: JobRow, outcome: Pick<JobRow, 'state' | 'error'> & { articleId?: string },
    reply: WriterReply | undefined) {
    await this.db.update(contentWritingJobs).set({ ...outcome, finishedAt: new Date(), model: reply?.model ?? null,
      inputTokens: reply?.inputTokens ?? null, outputTokens: reply?.outputTokens ?? null })
      .where(eq(contentWritingJobs.id, job.id));
  }

  // A failed job hands the headline back to the queue, unless someone wrote it meanwhile.
  private async reopen(headlineId: string) {
    await this.db.update(contentHeadlines).set({ state: 'scheduled', updatedAt: new Date() })
      .where(and(eq(contentHeadlines.id, headlineId), eq(contentHeadlines.state, 'writing')));
  }
}

@Injectable()
export class ContentWriter implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ClaimedJob>;

  constructor(@Inject(ContentWritingService) writing: ContentWritingService) {
    this.worker = new QueueWorker({
      name: ContentWriter.name,
      parallel: parallelJobs,
      prepare: () => writing.failStale(),
      claim: () => writing.claim(),
      run: (claimed, signal) => writing.write(claimed, signal),
      lost: 'A writing job could not be recorded.',
      unavailable: 'The writing queue could not be serviced. It will be checked again.',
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
