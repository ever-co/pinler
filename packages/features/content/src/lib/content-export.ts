// SPDX-License-Identifier: Apache-2.0
// The tables a person downloads of what Pinler holds for a project, and the names of the files.
import type { CsvRow } from '@ever-pinler/kit-ui';
import type { ContentHeadline } from '@ever-pinler/runtime-api-client/api';

export type ExportedHeadline = Pick<
  ContentHeadline,
  | 'id'
  | 'headline'
  | 'slug'
  | 'keyword'
  | 'state'
  | 'origin'
  | 'prioritized'
  | 'evidence'
  | 'scheduledAt'
  | 'decidedAt'
  | 'createdAt'
>;

/** An article at its current version. */
export interface ExportedArticle {
  id: string;
  headlineId: string;
  title: string;
  slug: string;
  state: string;
  revision: number;
  publishedRevision: number | null;
  publishedAt: string | null;
  approvedAt: string | null;
  language: string;
  origin: string;
  metaDescription: string;
  sources: readonly string[];
  cover: { url: string } | null;
  versions: readonly unknown[];
  createdAt: string;
  updatedAt: string;
}

/** Something that was sent for an article. */
export interface SentEntry {
  articleId: string;
  /** What it went through, such as a webhook or a site. */
  channel: string;
  target: string;
  event: string;
  revision: number | null;
  state: string;
  address: string | null;
  error: string | null;
  attempts: number;
  createdAt: string;
  sentAt: string | null;
}

export interface ContentTables {
  headlines: readonly ExportedHeadline[];
  articles: readonly ExportedArticle[];
  publishing: readonly SentEntry[];
}

export interface ExportOrigin {
  exportedAt: string;
  project: { domain: string };
}

export type ExportName = 'content' | 'articles' | 'keywords' | 'publishing';

/** Named for the site and the day, so the files of several exports stand in the order of their days. */
export function exportFileName({ exportedAt, project }: ExportOrigin, name: ExportName, ending: 'json' | 'csv'): string {
  const day = exportedAt.slice(0, 10);
  return `${project.domain}-${name}-${day}.${ending}`;
}

const articleColumns = [
  'article_id',
  'title',
  'slug',
  'keyword',
  'state',
  'revision',
  'published_revision',
  'published_at',
  'approved_at',
  'language',
  'origin',
  'meta_description',
  'sources',
  'cover_image',
  'versions',
  'created_at',
  'updated_at',
];

/** One row for each article as it is now. The text of every version is in the JSON file. */
export function articleRows({ headlines, articles }: Pick<ContentTables, 'headlines' | 'articles'>): CsvRow[] {
  const keywords = new Map(headlines.map(({ id, keyword }) => [id, keyword]));
  const rows = articles.map((article): CsvRow => [
    article.id,
    article.title,
    article.slug,
    keywords.get(article.headlineId),
    article.state,
    article.revision,
    article.publishedRevision,
    article.publishedAt,
    article.approvedAt,
    article.language,
    article.origin,
    article.metaDescription,
    article.sources.join(' '),
    article.cover?.url,
    article.versions.length,
    article.createdAt,
    article.updatedAt,
  ]);
  return [articleColumns, ...rows];
}

const keywordColumns = [
  'headline_id',
  'headline',
  'slug',
  'keyword',
  'state',
  'origin',
  'prioritized',
  'monthly_searches',
  'difficulty',
  'intent',
  'competitor',
  'competitor_position',
  'research_run_id',
  'scheduled_at',
  'decided_at',
  'created_at',
];

/** Every headline in every state, with the figures of the search it was suggested from. */
export function keywordRows({ headlines }: Pick<ContentTables, 'headlines'>): CsvRow[] {
  const rows = headlines.map((item): CsvRow => [
    item.id,
    item.headline,
    item.slug,
    item.keyword,
    item.state,
    item.origin,
    String(item.prioritized),
    item.evidence?.volume,
    item.evidence?.difficulty,
    item.evidence?.intent,
    item.evidence?.competitor,
    item.evidence?.position,
    item.evidence?.runId,
    item.scheduledAt,
    item.decidedAt,
    item.createdAt,
  ]);
  return [keywordColumns, ...rows];
}

const publishingColumns = [
  'created_at',
  'sent_at',
  'article_id',
  'article_title',
  'channel',
  'target',
  'event',
  'revision',
  'state',
  'address',
  'attempts',
  'error',
];

/** Everything that was sent, in the order of the export: the oldest first. */
export function publishingRows({ articles, publishing }: Pick<ContentTables, 'articles' | 'publishing'>): CsvRow[] {
  const titles = new Map(articles.map(({ id, title }) => [id, title]));
  const rows = publishing.map((entry): CsvRow => [
    entry.createdAt,
    entry.sentAt,
    entry.articleId,
    titles.get(entry.articleId),
    entry.channel,
    entry.target,
    entry.event,
    entry.revision,
    entry.state,
    entry.address,
    entry.attempts,
    entry.error,
  ]);
  return [publishingColumns, ...rows];
}
