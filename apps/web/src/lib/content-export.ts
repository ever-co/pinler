import type { ArticleCheck, ArticleOrigin, ArticleState, ContentHeadline, ContentSettings } from './content';
import type { ArticleCover } from './covers';
import type { CsvRow } from './export';

export interface ExportedHeadline extends ContentHeadline {
  decidedAt: string | null;
  createdAt: string;
}
export interface ExportedVersion {
  id: string;
  revision: number;
  title: string;
  slug: string;
  metaDescription: string;
  markdown: string;
  sources: string[];
  cover: ArticleCover | null;
  origin: ArticleOrigin;
  contentHash: string;
  createdAt: string;
}
export interface ExportedArticle extends Omit<ExportedVersion, 'id'> {
  id: string;
  headlineId: string;
  language: string;
  checks: ArticleCheck[];
  state: ArticleState;
  approvedAt: string | null;
  publishedRevision: number | null;
  publishedAt: string | null;
  updatedAt: string;
  versions: ExportedVersion[];
}
export interface PublishingEntry {
  articleId: string;
  channel: 'webhook' | 'github' | 'wordpress' | 'ghost' | 'indexnow';
  target: string;
  event: 'article.published' | 'article.unpublished';
  revision: number | null;
  state: string;
  address: string | null;
  error: string | null;
  attempts: number;
  createdAt: string;
  sentAt: string | null;
}
export interface ContentExport {
  format: 'pinler-content-export';
  version: 1;
  exportedAt: string;
  project: { id: string; name: string; domain: string; market: string; language: string };
  settings: ContentSettings;
  headlines: ExportedHeadline[];
  articles: ExportedArticle[];
  publishing: PublishingEntry[];
  indexing: Record<string, unknown>[];
  searchPerformance: Record<string, unknown>[];
}

export type ExportTable = 'content' | 'articles' | 'keywords' | 'publishing';

export function contentExportPath(projectId: string) {
  return 'projects/' + projectId + '/content/export';
}

// Named for the site and the day, so several exports of one project sort by date.
export function exportFileName(document: Pick<ContentExport, 'exportedAt' | 'project'>, table: ExportTable,
  extension: 'json' | 'csv') {
  const day = document.exportedAt.slice(0, 10);
  return document.project.domain + '-' + table + '-' + day + '.' + extension;
}

function keywordsByHeadline(headlines: ExportedHeadline[]) {
  return new Map(headlines.map(headline => [headline.id, headline.keyword]));
}

// One row per article at its current version. The text of every version is in the JSON.
export function articleRows(document: ContentExport) {
  const keywords = keywordsByHeadline(document.headlines);
  const rows: CsvRow[] = [['article_id', 'title', 'slug', 'keyword', 'state', 'revision', 'published_revision',
    'published_at', 'approved_at', 'language', 'origin', 'meta_description', 'sources', 'cover_image', 'versions',
    'created_at', 'updated_at']];
  for (const article of document.articles) {
    rows.push([article.id, article.title, article.slug, keywords.get(article.headlineId), article.state,
      article.revision, article.publishedRevision, article.publishedAt, article.approvedAt, article.language,
      article.origin, article.metaDescription, article.sources.join(' '), article.cover?.url, article.versions.length,
      article.createdAt, article.updatedAt]);
  }
  return rows;
}

// Every headline in every state, with the search figures it was suggested from.
export function keywordRows(document: ContentExport) {
  const rows: CsvRow[] = [['headline_id', 'headline', 'slug', 'keyword', 'state', 'origin', 'prioritized',
    'monthly_searches', 'difficulty', 'intent', 'competitor', 'competitor_position', 'research_run_id',
    'scheduled_at', 'decided_at', 'created_at']];
  for (const headline of document.headlines) {
    const evidence = headline.evidence;
    rows.push([headline.id, headline.headline, headline.slug, headline.keyword, headline.state, headline.origin,
      String(headline.prioritized), evidence?.volume, evidence?.difficulty, evidence?.intent, evidence?.competitor,
      evidence?.position, evidence?.runId, headline.scheduledAt, headline.decidedAt, headline.createdAt]);
  }
  return rows;
}

// Everything sent for each article, oldest first, as the export lists it.
export function publishingRows(document: ContentExport) {
  const titles = new Map(document.articles.map(article => [article.id, article.title]));
  const rows: CsvRow[] = [['created_at', 'sent_at', 'article_id', 'article_title', 'channel', 'target', 'event',
    'revision', 'state', 'address', 'attempts', 'error']];
  for (const entry of document.publishing) {
    rows.push([entry.createdAt, entry.sentAt, entry.articleId, titles.get(entry.articleId), entry.channel,
      entry.target, entry.event, entry.revision, entry.state, entry.address, entry.attempts, entry.error]);
  }
  return rows;
}
