import { and, eq, isNotNull, sql } from 'drizzle-orm';
import type { SearchPage } from '@ever-pinler/providers';
import { articleUrl } from './content-site.service.js';
import type { ResearchDatabase } from './database.js';
import { pageKey } from './internal-links.js';
import { contentArticleClicks, contentArticles, contentArticleVersions } from './schema.js';

type Writer = Pick<ResearchDatabase['db'], 'select' | 'insert'>;

export interface ClicksReport { pages: SearchPage[]; complete: boolean }
export interface ClicksReports { current: ClicksReport; previous: ClicksReport }
interface Figures { clicks: number; impressions: number }

// Rows for the same page, such as one with a #section, count together.
function byPage(report: ClicksReport) {
  const pages = new Map<string, Figures>();
  for (const page of report.pages) {
    const key = pageKey(page.url);
    if (!key) continue;
    const counted = pages.get(key) ?? { clicks: 0, impressions: 0 };
    counted.clicks += page.clicks;
    counted.impressions += page.impressions;
    pages.set(key, counted);
  }
  return pages;
}

// A page missing from a report that was not cut short had no clicks. Missing from a cut report, it is unknown.
function figuresOf(pages: Map<string, Figures>, key: string, complete: boolean): Figures | null {
  const page = pages.get(key);
  if (page) return { clicks: Math.round(page.clicks), impressions: Math.round(page.impressions) };
  if (complete) return { clicks: 0, impressions: 0 };
  return null;
}

// Saves what Search Console reported for each published article at its current address. Returns how many it saved.
export async function saveArticleClicks(db: Writer, projectId: string, articleAddress: string, reports: ClicksReports,
  now: Date) {
  const published = await db.select({ id: contentArticles.id, slug: contentArticleVersions.slug }).from(contentArticles)
    .innerJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
      eq(contentArticleVersions.revision, contentArticles.publishedRevision)))
    .where(and(eq(contentArticles.projectId, projectId), isNotNull(contentArticles.publishedRevision)));
  const current = byPage(reports.current);
  const previous = byPage(reports.previous);
  const values = [];
  for (const article of published) {
    const url = articleUrl(articleAddress, article.slug);
    const key = pageKey(url);
    if (!key) continue;
    const latest = figuresOf(current, key, reports.current.complete);
    const before = figuresOf(previous, key, reports.previous.complete);
    if (!latest || !before) continue;
    values.push({ articleId: article.id, url, clicks: latest.clicks, impressions: latest.impressions,
      previousClicks: before.clicks, previousImpressions: before.impressions, readAt: now });
  }
  if (!values.length) return 0;
  values.sort((a, b) => a.articleId.localeCompare(b.articleId));
  await db.insert(contentArticleClicks).values(values).onConflictDoUpdate({ target: contentArticleClicks.articleId,
    set: { url: sql`excluded.url`, clicks: sql`excluded.clicks`, impressions: sql`excluded.impressions`,
      previousClicks: sql`excluded.previous_clicks`, previousImpressions: sql`excluded.previous_impressions`,
      readAt: sql`excluded.read_at` } });
  return values.length;
}
