import { Inject, Injectable } from '@nestjs/common';
import { asc, eq } from 'drizzle-orm';
import { checkView } from './content-index-checks.service.js';
import { ContentPlanService, headlineView } from './content-plan.service.js';
import { ResearchDatabase } from './database.js';
import { ResearchService } from './research.service.js';
import {
  contentArticleClicks, contentArticles, contentArticleVersions, contentCmsConnections, contentCmsSyncs, contentDeliveries,
  contentHeadlines, contentIndexChecks, contentIndexPings, contentRepositorySyncs, contentWebhooks, type CmsConnectionKind,
  type ContentEvent,
} from './schema.js';

export const contentExportFormat = 'pinler-content-export';
export const contentExportVersion = 1;

type VersionRow = typeof contentArticleVersions.$inferSelect;
type DeliveryRow = typeof contentDeliveries.$inferSelect;
type RepositorySyncRow = typeof contentRepositorySyncs.$inferSelect;
type CmsSyncRow = typeof contentCmsSyncs.$inferSelect;
type PingRow = typeof contentIndexPings.$inferSelect;

export type PublishingChannel = 'webhook' | 'github' | CmsConnectionKind | 'indexnow';

// One thing Pinler sent somewhere for an article, whatever the channel.
export interface PublishingEntry {
  articleId: string;
  channel: PublishingChannel;
  target: string;
  event: ContentEvent;
  revision: number | null;
  state: string;
  address: string | null;
  error: string | null;
  attempts: number;
  createdAt: Date;
  sentAt: Date | null;
}

// A webhook address often carries a token in its path or query, so the export names only its site.
function webhookTarget(url: string) {
  return new URL(url).origin;
}

function deliveryEntry(row: DeliveryRow, url: string): PublishingEntry {
  return { articleId: row.articleId, channel: 'webhook', target: webhookTarget(url), event: row.event,
    revision: row.revision, state: row.state, address: null, error: row.error, attempts: row.attempts,
    createdAt: row.createdAt, sentAt: row.deliveredAt };
}

function repositoryEntry(row: RepositorySyncRow): PublishingEntry {
  return { articleId: row.articleId, channel: 'github', target: row.repository, event: row.event,
    revision: row.revision, state: row.state, address: row.pullRequestUrl, error: row.error, attempts: row.attempts,
    createdAt: row.createdAt, sentAt: row.sentAt };
}

function cmsEntry(row: CmsSyncRow, kind: CmsConnectionKind, siteUrl: string): PublishingEntry {
  return { articleId: row.articleId, channel: kind, target: siteUrl, event: row.event, revision: row.revision,
    state: row.state, address: row.remoteUrl, error: row.error, attempts: row.attempts, createdAt: row.createdAt,
    sentAt: row.sentAt };
}

function pingEntry(row: PingRow): PublishingEntry {
  return { articleId: row.articleId, channel: 'indexnow', target: 'IndexNow', event: row.event, revision: null,
    state: row.state, address: row.url, error: row.error, attempts: row.attempts, createdAt: row.createdAt,
    sentAt: row.sentAt };
}

function byCreation(first: PublishingEntry, second: PublishingEntry) {
  const difference = first.createdAt.getTime() - second.createdAt.getTime();
  if (difference !== 0) return difference;
  return first.channel.localeCompare(second.channel);
}

function versionsByArticle(rows: VersionRow[]) {
  const grouped = new Map<string, Omit<VersionRow, 'articleId'>[]>();
  for (const { articleId, ...version } of rows) {
    const versions = grouped.get(articleId) ?? [];
    versions.push(version);
    grouped.set(articleId, versions);
  }
  return grouped;
}

// Everything Pinler holds about a project's content, as one document a person or an agent can keep or move.
// Sealed credentials, signing secrets and the IndexNow key stay out.
@Injectable()
export class ContentExportService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ContentPlanService) private readonly plan: ContentPlanService) {}
  private get db() { return this.storage.db; }

  async export(tenant: string, projectId: string) {
    const project = await this.research.project(tenant, projectId);
    const settings = await this.plan.settings(tenant, projectId);
    const headlines = await this.db.select().from(contentHeadlines).where(eq(contentHeadlines.projectId, projectId))
      .orderBy(asc(contentHeadlines.createdAt), asc(contentHeadlines.id));
    return {
      format: contentExportFormat,
      version: contentExportVersion,
      exportedAt: new Date(),
      project: { id: project.id, name: project.name, domain: project.domain, market: project.market,
        language: project.language },
      settings,
      headlines: headlines.map(headlineView),
      articles: await this.articles(projectId),
      publishing: await this.publishing(projectId),
      indexing: await this.indexing(projectId),
      searchPerformance: await this.searchPerformance(projectId),
    };
  }

  private async articles(projectId: string) {
    const articles = await this.db.select().from(contentArticles).where(eq(contentArticles.projectId, projectId))
      .orderBy(asc(contentArticles.createdAt), asc(contentArticles.id));
    const versions = await this.db.select({ version: contentArticleVersions }).from(contentArticleVersions)
      .innerJoin(contentArticles, eq(contentArticles.id, contentArticleVersions.articleId))
      .where(eq(contentArticles.projectId, projectId))
      .orderBy(asc(contentArticleVersions.articleId), asc(contentArticleVersions.revision));
    const grouped = versionsByArticle(versions.map(row => row.version));
    return articles.map(article => ({ ...article, versions: grouped.get(article.id) ?? [] }));
  }

  private async publishing(projectId: string) {
    const deliveries = await this.db.select({ delivery: contentDeliveries, url: contentWebhooks.url })
      .from(contentDeliveries).innerJoin(contentWebhooks, eq(contentWebhooks.id, contentDeliveries.webhookId))
      .where(eq(contentWebhooks.projectId, projectId))
      .orderBy(asc(contentDeliveries.createdAt), asc(contentDeliveries.id));
    const repository = await this.db.select().from(contentRepositorySyncs)
      .where(eq(contentRepositorySyncs.projectId, projectId))
      .orderBy(asc(contentRepositorySyncs.createdAt), asc(contentRepositorySyncs.id));
    const cms = await this.db.select({ sync: contentCmsSyncs, kind: contentCmsConnections.kind,
      siteUrl: contentCmsConnections.siteUrl })
      .from(contentCmsSyncs).innerJoin(contentCmsConnections, eq(contentCmsConnections.id, contentCmsSyncs.connectionId))
      .where(eq(contentCmsConnections.projectId, projectId))
      .orderBy(asc(contentCmsSyncs.createdAt), asc(contentCmsSyncs.id));
    const pings = await this.db.select().from(contentIndexPings).where(eq(contentIndexPings.projectId, projectId))
      .orderBy(asc(contentIndexPings.createdAt), asc(contentIndexPings.id));
    const entries = [
      ...deliveries.map(row => deliveryEntry(row.delivery, row.url)),
      ...repository.map(repositoryEntry),
      ...cms.map(row => cmsEntry(row.sync, row.kind, row.siteUrl)),
      ...pings.map(pingEntry),
    ];
    return entries.sort(byCreation);
  }

  private async indexing(projectId: string) {
    const rows = await this.db.select({ check: contentIndexChecks, title: contentArticles.title })
      .from(contentIndexChecks).innerJoin(contentArticles, eq(contentArticles.id, contentIndexChecks.articleId))
      .where(eq(contentIndexChecks.projectId, projectId))
      .orderBy(asc(contentIndexChecks.createdAt), asc(contentIndexChecks.id));
    return rows.map(row => checkView(row.check, row.title));
  }

  private async searchPerformance(projectId: string) {
    const rows = await this.db.select({ clicks: contentArticleClicks }).from(contentArticleClicks)
      .innerJoin(contentArticles, eq(contentArticles.id, contentArticleClicks.articleId))
      .where(eq(contentArticles.projectId, projectId))
      .orderBy(asc(contentArticles.createdAt), asc(contentArticles.id));
    return rows.map(row => row.clicks);
  }
}
