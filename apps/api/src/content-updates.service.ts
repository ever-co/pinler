import { Inject, Injectable } from '@nestjs/common';
import { and, asc, eq, gte, isNotNull, sql } from 'drizzle-orm';
import { articleUrl, siteOf } from './content-site.service.js';
import { ResearchDatabase } from './database.js';
import { ResearchService } from './research.service.js';
import { contentArticleClicks, contentArticles, contentArticleVersions, contentHeadlines } from './schema.js';
import { linksKnownAfter, siteLinks, suggestionsFor } from './site-links.js';

// The oldest published articles are looked at first: they are the likeliest to miss what came after them.
const scannedArticles = 200;
const pagesPerArticle = 3;
const listedArticles = 50;
// An article is losing clicks when it had at least 20 in the four weeks before and kept at most 70% of them.
const leastPreviousClicks = 20;
const keptTenths = 7;

@Injectable()
export class ContentUpdatesService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService) {}
  private get db() { return this.storage.db; }

  async updates(tenant: string, projectId: string) {
    const project = await this.research.project(tenant, projectId);
    const newerPages = await this.newerPages(projectId, project.domain.toLowerCase());
    const losingClicks = await this.losingClicks(projectId);
    return { newerPages, losingClicks };
  }

  // Published articles that could link to pages Pinler found after they went out, or to articles published since.
  private async newerPages(projectId: string, domain: string) {
    const links = await siteLinks(this.db, projectId);
    const articles = await this.db.select({ articleId: contentArticles.id, title: contentArticles.title,
      markdown: contentArticles.markdown, keyword: contentHeadlines.keyword, slug: contentArticleVersions.slug,
      publishedAt: contentArticles.publishedAt }).from(contentArticles)
      .innerJoin(contentHeadlines, eq(contentHeadlines.id, contentArticles.headlineId))
      .innerJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
        eq(contentArticleVersions.revision, contentArticles.publishedRevision)))
      .where(and(eq(contentArticles.projectId, projectId), isNotNull(contentArticles.publishedRevision)))
      .orderBy(asc(contentArticles.publishedAt), asc(contentArticles.id)).limit(scannedArticles);
    const found = [];
    for (const article of articles) {
      const publishedAt = article.publishedAt;
      if (!publishedAt) continue;
      const pages = suggestionsFor(linksKnownAfter(links, publishedAt), article, domain, pagesPerArticle);
      if (!pages.length) continue;
      const url = links.articleAddress ? articleUrl(links.articleAddress, article.slug) : null;
      found.push({ articleId: article.articleId, title: article.title, slug: article.slug, url, publishedAt, pages });
      if (found.length === listedArticles) break;
    }
    return found;
  }

  // Figures read at an older address of the article are left out: they describe a page the article no longer has.
  private async losingClicks(projectId: string) {
    const site = await siteOf(this.db, projectId);
    const address = site?.articleAddress;
    if (!address) return [];
    const kept = sql`${contentArticleClicks.clicks} * 10 <= ${contentArticleClicks.previousClicks} * ${keptTenths}`;
    const rows = await this.db.select({ articleId: contentArticles.id, title: contentArticles.title,
      slug: contentArticleVersions.slug, publishedAt: contentArticles.publishedAt, url: contentArticleClicks.url,
      clicks: contentArticleClicks.clicks, impressions: contentArticleClicks.impressions,
      previousClicks: contentArticleClicks.previousClicks, previousImpressions: contentArticleClicks.previousImpressions,
      readAt: contentArticleClicks.readAt }).from(contentArticleClicks)
      .innerJoin(contentArticles, eq(contentArticles.id, contentArticleClicks.articleId))
      .innerJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
        eq(contentArticleVersions.revision, contentArticles.publishedRevision)))
      .where(and(eq(contentArticles.projectId, projectId), gte(contentArticleClicks.previousClicks, leastPreviousClicks),
        kept))
      .orderBy(sql`${contentArticleClicks.previousClicks} - ${contentArticleClicks.clicks} desc`, asc(contentArticles.id))
      .limit(listedArticles);
    return rows.filter(row => row.url === articleUrl(address, row.slug));
  }
}
