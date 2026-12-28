import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, isNotNull, isNull, sql } from 'drizzle-orm';
import { articleHtml } from '@ever-pinler/providers';
import { wordCount } from './article-checks.js';
import { articleKind, articleKinds, ContentArticlesService, jsonLd, toolTitle, type ArticleKind } from './content-articles.service.js';
import { queueCmsSyncs } from './content-cms.service.js';
import { queueIndexChecks, stopIndexChecks } from './content-index-checks.service.js';
import { queuePings } from './content-indexing.service.js';
import { queueRepositorySync } from './content-repository.service.js';
import { siteArticleUrl, siteOf } from './content-site.service.js';
import { ResearchDatabase } from './database.js';
import type { ApproveArticleDto } from './dto.js';
import { projectNofollowRule } from './external-links.js';
import { ResearchService, type Page } from './research.service.js';
import { contentArticles, contentArticleVersions, contentDeliveries, contentHeadlines, contentWebhooks,
  type ContentEvent } from './schema.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
type ArticleRow = typeof contentArticles.$inferSelect;
type VersionRow = typeof contentArticleVersions.$inferSelect;

// Every enabled webhook of the project hears about the change, in the same transaction as the change.
async function queueDeliveries(tx: Transaction, projectId: string, articleId: string, event: ContentEvent,
  revision: number) {
  const hooks = await tx.select({ id: contentWebhooks.id }).from(contentWebhooks).where(and(
    eq(contentWebhooks.projectId, projectId), eq(contentWebhooks.enabled, true), isNull(contentWebhooks.removedAt)));
  if (!hooks.length) return;
  await tx.insert(contentDeliveries).values(hooks.map(hook => ({ webhookId: hook.id, articleId, event, revision })));
}

async function versionSlug(tx: Transaction, articleId: string, revision: number) {
  const [version] = await tx.select({ slug: contentArticleVersions.slug }).from(contentArticleVersions)
    .where(and(eq(contentArticleVersions.articleId, articleId), eq(contentArticleVersions.revision, revision)));
  return version!.slug;
}

function publishedSummary(article: ArticleRow, version: VersionRow, url: string | null, kind: ArticleKind) {
  return { id: article.id, kind, slug: version.slug, url, title: version.title, metaDescription: version.metaDescription,
    language: article.language, revision: version.revision, sources: version.sources, cover: version.cover,
    toolTitle: toolTitle(version.tool), wordCount: wordCount(version.markdown), publishedAt: article.publishedAt,
    updatedAt: version.createdAt };
}

function kindCondition(kind: ArticleKind) {
  if (kind === 'article') return isNull(contentHeadlines.source);
  return sql`${contentHeadlines.source}->>'kind' = ${kind}`;
}

@Injectable()
export class ContentPublishingService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ContentArticlesService) private readonly articles: ContentArticlesService) {}
  private get db() { return this.storage.db; }

  private async article(tenant: string, projectId: string, articleId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(contentArticles).where(and(eq(contentArticles.projectId, projectId),
      eq(contentArticles.id, articleId)));
    if (!row) throw new NotFoundException('Article was not found.');
    return row;
  }

  // Publishes exactly the approved content that was read. Publishing the same revision again changes nothing.
  async publish(tenant: string, projectId: string, articleId: string, input: ApproveArticleDto) {
    const row = await this.article(tenant, projectId, articleId);
    if (input.contentHash !== row.contentHash) {
      throw new ConflictException('The article changed since you read it. Read it again and publish what you read.');
    }
    if (row.state !== 'approved') throw new ConflictException('Approve this version before publishing it.');
    if (row.publishedRevision === row.revision) return this.articles.read(tenant, projectId, articleId);
    await this.db.transaction(async tx => {
      const now = new Date();
      const [saved] = await tx.update(contentArticles).set({ publishedRevision: row.revision, publishedAt: now,
        updatedAt: now })
        .where(and(eq(contentArticles.id, row.id), eq(contentArticles.contentHash, row.contentHash),
          eq(contentArticles.state, 'approved'))).returning();
      if (!saved) throw new ConflictException('The article changed meanwhile. Read it again.');
      await queueDeliveries(tx, projectId, row.id, 'article.published', row.revision);
      const slugs = [row.slug];
      if (row.publishedRevision !== null) slugs.push(await versionSlug(tx, row.id, row.publishedRevision));
      await queuePings(tx, projectId, row.id, 'article.published', slugs);
      await queueIndexChecks(tx, projectId, row.id, row.slug);
      await queueRepositorySync(tx, projectId, row.id, 'article.published', row.slug);
      await queueCmsSyncs(tx, projectId, row.id, 'article.published', row.revision);
    });
    return this.articles.read(tenant, projectId, articleId);
  }

  // Takes the article off the sites that read it. The article and its versions stay in the workspace.
  async unpublish(tenant: string, projectId: string, articleId: string) {
    const row = await this.article(tenant, projectId, articleId);
    const revision = row.publishedRevision;
    if (revision === null) return this.articles.read(tenant, projectId, articleId);
    await this.db.transaction(async tx => {
      const [saved] = await tx.update(contentArticles).set({ publishedRevision: null, publishedAt: null,
        updatedAt: new Date() })
        .where(and(eq(contentArticles.id, row.id), eq(contentArticles.publishedRevision, revision))).returning();
      if (!saved) throw new ConflictException('The article changed meanwhile. Read it again.');
      await queueDeliveries(tx, projectId, row.id, 'article.unpublished', revision);
      const slug = await versionSlug(tx, row.id, revision);
      await queuePings(tx, projectId, row.id, 'article.unpublished', [slug]);
      await stopIndexChecks(tx, row.id);
      await queueRepositorySync(tx, projectId, row.id, 'article.unpublished', slug);
      await queueCmsSyncs(tx, projectId, row.id, 'article.unpublished', null);
    });
    return this.articles.read(tenant, projectId, articleId);
  }

  private publishedQuery(projectId: string, filter: { slug?: string; kind?: ArticleKind }) {
    const conditions = [eq(contentArticles.projectId, projectId), isNotNull(contentArticles.publishedRevision)];
    if (filter.slug !== undefined) conditions.push(eq(contentArticleVersions.slug, filter.slug));
    if (filter.kind) conditions.push(kindCondition(filter.kind));
    return this.db.select({ article: contentArticles, version: contentArticleVersions,
      keyword: contentHeadlines.keyword, source: contentHeadlines.source }).from(contentArticles)
      .innerJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
        eq(contentArticleVersions.revision, contentArticles.publishedRevision)))
      .innerJoin(contentHeadlines, eq(contentHeadlines.id, contentArticles.headlineId))
      .where(and(...conditions));
  }

  async published(tenant: string, projectId: string, page: Page, kind?: string) {
    await this.research.project(tenant, projectId);
    const known = kind === undefined || (articleKinds as readonly string[]).includes(kind);
    if (!known) throw new BadRequestException('Use kind=article, kind=news or kind=video.');
    const rows = await this.publishedQuery(projectId, { kind: kind as ArticleKind | undefined })
      .orderBy(desc(contentArticles.publishedAt), desc(contentArticles.id)).limit(page.limit).offset(page.offset);
    const site = await siteOf(this.db, projectId);
    return rows.map(({ article, version, source }) =>
      publishedSummary(article, version, siteArticleUrl(site, version.slug), articleKind({ source })));
  }

  async publishedBySlug(tenant: string, projectId: string, slug: string) {
    await this.research.project(tenant, projectId);
    const [found] = await this.publishedQuery(projectId, { slug })
      .orderBy(desc(contentArticles.publishedAt), desc(contentArticles.id)).limit(1);
    if (!found) throw new NotFoundException('No published article uses this slug.');
    const { article, version, keyword, source } = found;
    const url = siteArticleUrl(await siteOf(this.db, projectId), version.slug);
    const structured = { ...version, language: article.language, createdAt: article.createdAt,
      updatedAt: version.createdAt, publishedAt: article.publishedAt };
    const nofollow = await projectNofollowRule(this.db, projectId);
    return { ...publishedSummary(article, version, url, articleKind({ source })), markdown: version.markdown,
      tool: version.tool, html: articleHtml(version.markdown, { nofollow, tool: version.tool }),
      jsonLd: jsonLd(structured, { keyword, source }, url) };
  }
}
