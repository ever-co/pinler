import { randomBytes, randomUUID } from 'node:crypto';
import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, count, desc, eq, isNull } from 'drizzle-orm';
import { CredentialVault } from './credential-vault.js';
import { ResearchDatabase } from './database.js';
import type { ContentWebhookDto, ContentWebhookUpdateDto } from './dto.js';
import { ResearchService, type Page } from './research.service.js';
import { contentArticles, contentDeliveries, contentWebhooks } from './schema.js';

type WebhookRow = typeof contentWebhooks.$inferSelect;
type DeliveryRow = typeof contentDeliveries.$inferSelect;

const maxWebhooks = 10;
export const webhookVaultProvider = 'content-webhook';
export const removedMessage = 'The webhook was removed.';

// Operators who deliver to sites on their own network opt in. Everyone else reaches public addresses over HTTPS.
export function privateHostsAllowed() {
  return process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS === 'true';
}

function webhookView(row: WebhookRow) {
  const { secret: _secret, projectId: _project, removedAt: _removed, ...view } = row;
  return view;
}

export function deliveryView(row: DeliveryRow, articleTitle: string) {
  const { lease: _lease, ...view } = row;
  return { ...view, articleTitle };
}

function webhookUrl(value: string) {
  let url: URL;
  try {
    url = new URL(value);
  } catch {
    throw new BadRequestException('Enter the full address of the webhook, starting with https://.');
  }
  const secure = url.protocol === 'https:';
  const localPlainHttp = url.protocol === 'http:' && privateHostsAllowed();
  if (!secure && !localPlainHttp) throw new BadRequestException('The webhook address must start with https://.');
  const carriesLogin = url.username !== '' || url.password !== '';
  if (carriesLogin) {
    throw new BadRequestException('Leave the user name and password out of the address. Pinler signs every request instead.');
  }
  return url.href;
}

@Injectable()
export class ContentWebhooksService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(CredentialVault) private readonly vault: CredentialVault) {}
  private get db() { return this.storage.db; }

  private async webhook(tenant: string, projectId: string, webhookId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(contentWebhooks).where(and(eq(contentWebhooks.projectId, projectId),
      eq(contentWebhooks.id, webhookId), isNull(contentWebhooks.removedAt)));
    if (!row) throw new NotFoundException('Webhook was not found.');
    return row;
  }

  async list(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select().from(contentWebhooks).where(and(eq(contentWebhooks.projectId, projectId),
      isNull(contentWebhooks.removedAt))).orderBy(asc(contentWebhooks.createdAt), asc(contentWebhooks.id));
    return rows.map(webhookView);
  }

  // The signing secret is shown once, here. Pinler keeps it sealed and never returns it again.
  async create(tenant: string, projectId: string, input: ContentWebhookDto) {
    await this.research.project(tenant, projectId);
    const url = webhookUrl(input.url);
    const [kept] = await this.db.select({ total: count() }).from(contentWebhooks)
      .where(and(eq(contentWebhooks.projectId, projectId), isNull(contentWebhooks.removedAt)));
    if (kept!.total >= maxWebhooks) {
      throw new ConflictException('A project keeps at most ' + maxWebhooks + ' webhooks. Remove one first.');
    }
    const id = randomUUID();
    const secret = 'whsec_' + randomBytes(32).toString('base64url');
    const sealed = this.vault.seal({ secret }, tenant, webhookVaultProvider, id);
    const [row] = await this.db.insert(contentWebhooks).values({ id, projectId, url, secret: sealed }).returning();
    return { ...webhookView(row!), secret };
  }

  async update(tenant: string, projectId: string, webhookId: string, input: ContentWebhookUpdateDto) {
    const row = await this.webhook(tenant, projectId, webhookId);
    const [saved] = await this.db.update(contentWebhooks).set({ enabled: input.enabled, updatedAt: new Date() })
      .where(eq(contentWebhooks.id, row.id)).returning();
    return webhookView(saved!);
  }

  // Events still waiting for this webhook are dropped with the reason. Past deliveries stay readable in the log.
  async remove(tenant: string, projectId: string, webhookId: string) {
    const row = await this.webhook(tenant, projectId, webhookId);
    const removed = await this.db.transaction(async tx => {
      const now = new Date();
      const [saved] = await tx.update(contentWebhooks).set({ removedAt: now, enabled: false, updatedAt: now })
        .where(eq(contentWebhooks.id, row.id)).returning();
      await tx.update(contentDeliveries).set({ state: 'failed', error: removedMessage, updatedAt: now })
        .where(and(eq(contentDeliveries.webhookId, row.id), eq(contentDeliveries.state, 'queued')));
      return saved!;
    });
    return webhookView(removed);
  }

  async deliveries(tenant: string, projectId: string, webhookId: string, page: Page) {
    const row = await this.webhook(tenant, projectId, webhookId);
    const rows = await this.db.select({ delivery: contentDeliveries, title: contentArticles.title })
      .from(contentDeliveries).innerJoin(contentArticles, eq(contentArticles.id, contentDeliveries.articleId))
      .where(eq(contentDeliveries.webhookId, row.id))
      .orderBy(desc(contentDeliveries.createdAt), desc(contentDeliveries.id)).limit(page.limit).offset(page.offset);
    return rows.map(({ delivery, title }) => deliveryView(delivery, title));
  }

  // Sends an event again, from a fresh set of attempts. Also how a site that lost an event gets it back.
  async retry(tenant: string, projectId: string, deliveryId: string) {
    await this.research.project(tenant, projectId);
    const [found] = await this.db.select({ delivery: contentDeliveries, webhook: contentWebhooks,
      title: contentArticles.title }).from(contentDeliveries)
      .innerJoin(contentWebhooks, eq(contentWebhooks.id, contentDeliveries.webhookId))
      .innerJoin(contentArticles, eq(contentArticles.id, contentDeliveries.articleId))
      .where(and(eq(contentDeliveries.id, deliveryId), eq(contentWebhooks.projectId, projectId),
        isNull(contentWebhooks.removedAt)));
    if (!found) throw new NotFoundException('Delivery was not found.');
    if (found.delivery.state === 'sending') {
      throw new ConflictException('Pinler is sending this event right now. Read it again in a moment.');
    }
    if (!found.webhook.enabled) throw new ConflictException('Turn the webhook on before sending this event again.');
    const now = new Date();
    const [saved] = await this.db.update(contentDeliveries).set({ state: 'queued', attempts: 0, availableAt: now,
      error: null, responseStatus: null, lease: null, updatedAt: now })
      .where(and(eq(contentDeliveries.id, deliveryId), eq(contentDeliveries.state, found.delivery.state))).returning();
    if (!saved) throw new ConflictException('The delivery changed meanwhile. Read it again.');
    return deliveryView(saved, found.title);
  }
}
