import { createHmac, randomUUID } from 'node:crypto';
import { HttpException, Inject, Injectable, type BeforeApplicationShutdown,
  type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, eq, inArray, lte, sql } from 'drizzle-orm';
import { articleHtml, postPublic } from '@ever-pinler/providers';
import { articleKind } from './content-articles.service.js';
import { siteArticleUrl, siteOf } from './content-site.service.js';
import { privateHostsAllowed, removedMessage, webhookVaultProvider } from './content-webhooks.service.js';
import { CredentialVault } from './credential-vault.js';
import { ResearchDatabase } from './database.js';
import { projectNofollowRule } from './external-links.js';
import { QueueWorker } from './queue-worker.js';
import { nextAttemptAt, sendingLease } from './retry-schedule.js';
import { contentArticles, contentArticleVersions, contentDeliveries, contentHeadlines, contentWebhooks,
  projects } from './schema.js';

type WebhookRow = typeof contentWebhooks.$inferSelect;
type DeliveryRow = typeof contentDeliveries.$inferSelect;
type Outcome = Partial<Pick<DeliveryRow, 'state' | 'availableAt' | 'responseStatus' | 'error' | 'deliveredAt'>>;
interface ClaimedDelivery { delivery: DeliveryRow; webhook: WebhookRow; tenant: string }

const requestTimeout = 10_000;
const parallelDeliveries = 4;
const turnedOffMessage = 'The webhook was turned off. Turn it on and send the event again.';

export function webhookSignature(secret: string, timestamp: number, body: string) {
  return createHmac('sha256', secret).update(timestamp + '.' + body).digest('hex');
}

function reachError(error: unknown) {
  if (error instanceof HttpException) return error.message;
  const name = (error as { name?: string })?.name;
  if (name === 'TimeoutError') return 'The site did not answer within ' + requestTimeout / 1000 + ' seconds.';
  const message = error instanceof Error ? error.message : '';
  if (message.includes('public internet addresses')) return message;
  return 'The site could not be reached.';
}

@Injectable()
export class ContentDeliveryService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(CredentialVault) private readonly vault: CredentialVault) {}
  private get db() { return this.storage.db; }

  // A delivery claimed again after its lease keeps its id, so sites tell the repeat apart.
  async claim(): Promise<ClaimedDelivery | undefined> {
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ delivery: contentDeliveries, webhook: contentWebhooks, tenant: projects.tenant })
        .from(contentDeliveries).innerJoin(contentWebhooks, eq(contentWebhooks.id, contentDeliveries.webhookId))
        .innerJoin(projects, eq(projects.id, contentWebhooks.projectId))
        .where(and(inArray(contentDeliveries.state, ['queued', 'sending']), lte(contentDeliveries.availableAt, sql`now()`)))
        .orderBy(asc(contentDeliveries.availableAt), asc(contentDeliveries.id)).limit(1)
        .for('update', { of: contentDeliveries, skipLocked: true });
      if (!row) return undefined;
      const now = new Date();
      const [delivery] = await tx.update(contentDeliveries).set({ state: 'sending', lease: randomUUID(),
        attempts: sql`${contentDeliveries.attempts} + 1`, availableAt: new Date(now.getTime() + sendingLease),
        updatedAt: now }).where(eq(contentDeliveries.id, row.delivery.id)).returning();
      return { delivery: delivery!, webhook: row.webhook, tenant: row.tenant };
    });
  }

  // The event carries the article at the revision it was about, so a late delivery never sends newer content.
  private async payload(delivery: DeliveryRow, webhook: WebhookRow) {
    const [found] = await this.db.select({ article: contentArticles, version: contentArticleVersions,
      source: contentHeadlines.source })
      .from(contentArticles).innerJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
        eq(contentArticleVersions.revision, delivery.revision!)))
      .innerJoin(contentHeadlines, eq(contentHeadlines.id, contentArticles.headlineId))
      .where(eq(contentArticles.id, delivery.articleId));
    const { article, version, source } = found!;
    const kind = articleKind({ source });
    const url = siteArticleUrl(await siteOf(this.db, webhook.projectId), version.slug);
    const event = { id: delivery.id, event: delivery.event, occurredAt: delivery.createdAt, projectId: webhook.projectId };
    if (delivery.event === 'article.unpublished') {
      return { ...event, article: { id: article.id, kind, slug: version.slug, url, revision: version.revision } };
    }
    const nofollow = await projectNofollowRule(this.db, webhook.projectId);
    return { ...event, article: { id: article.id, kind, slug: version.slug, url, title: version.title,
      metaDescription: version.metaDescription, markdown: version.markdown,
      html: articleHtml(version.markdown, { nofollow, tool: version.tool }), language: article.language,
      revision: version.revision, sources: version.sources, cover: version.cover, tool: version.tool } };
  }

  async deliver({ delivery, webhook, tenant }: ClaimedDelivery, signal: AbortSignal) {
    if (webhook.removedAt) return this.record(delivery, { state: 'failed', error: removedMessage });
    if (!webhook.enabled) return this.record(delivery, { state: 'failed', error: turnedOffMessage });
    let status: number | null = null;
    try {
      const body = JSON.stringify(await this.payload(delivery, webhook));
      const { secret } = this.vault.open(webhook.secret, tenant, webhookVaultProvider, webhook.id);
      const timestamp = Math.floor(Date.now() / 1000);
      const headers = { 'content-type': 'application/json', 'pinler-event': delivery.event,
        'pinler-delivery': delivery.id, 'pinler-signature': 't=' + timestamp + ',v1=' + webhookSignature(secret, timestamp, body) };
      const sent = await postPublic(new URL(webhook.url), body, { headers, signal, timeoutMs: requestTimeout,
        allowPrivate: privateHostsAllowed() });
      status = sent.status;
      const accepted = status >= 200 && status < 300;
      if (accepted) {
        return await this.record(delivery, { state: 'delivered', responseStatus: status, error: null,
          deliveredAt: new Date() });
      }
      await this.later(delivery, status, 'The site answered ' + status + '.');
    } catch (error) {
      // A shutdown leaves the delivery to be claimed again once its lease ends.
      if (signal.aborted) return;
      await this.later(delivery, status, reachError(error));
    }
  }

  private async later(delivery: DeliveryRow, status: number | null, error: string) {
    const next = nextAttemptAt(delivery.attempts);
    if (!next) return this.record(delivery, { state: 'failed', responseStatus: status, error });
    await this.record(delivery, { state: 'queued', responseStatus: status, error, availableAt: next });
  }

  private async record(delivery: DeliveryRow, outcome: Outcome) {
    await this.db.update(contentDeliveries).set({ ...outcome, lease: null, updatedAt: new Date() })
      .where(and(eq(contentDeliveries.id, delivery.id), eq(contentDeliveries.lease, delivery.lease!)));
  }
}

@Injectable()
export class ContentDeliverer implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ClaimedDelivery>;

  constructor(@Inject(ContentDeliveryService) delivery: ContentDeliveryService) {
    this.worker = new QueueWorker({
      name: ContentDeliverer.name,
      parallel: parallelDeliveries,
      claim: () => delivery.claim(),
      run: (claimed, signal) => delivery.deliver(claimed, signal),
      lost: 'A webhook delivery could not be recorded.',
      unavailable: 'The webhook queue could not be serviced. It will be checked again.',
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
