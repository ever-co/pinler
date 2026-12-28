import { and, asc, desc, eq, isNotNull, sql } from 'drizzle-orm';
import { articleUrl, siteOf } from './content-site.service.js';
import type { ResearchDatabase } from './database.js';
import { linkedPages, pageKey, suggestLinks, type LinkCandidate } from './internal-links.js';
import { contentArticles, contentArticleVersions, contentLinkPages } from './schema.js';

type Reader = Pick<ResearchDatabase['db'], 'select'>;

// Enough pages to match an article against, read most clicked first.
const linkPageLimit = 2000;
const headingLine = /^#{1,6}\s+(.+)$/gm;

export interface SiteLinks {
  candidates: LinkCandidate[];
  skip: Set<string>;
  articleAddress: string | null;
  // When Pinler first knew each page: when a read or a person first listed it, or when the article was published.
  firstSeen: Map<string, Date>;
}

export interface LinkTopic {
  keyword: string | null;
  title: string;
  markdown?: string;
  slug?: string;
}

async function linkPages(db: Reader, projectId: string) {
  return db.select({ url: contentLinkPages.url, title: contentLinkPages.title, clicks: contentLinkPages.clicks,
    excluded: contentLinkPages.excluded, missingSince: contentLinkPages.missingSince,
    createdAt: contentLinkPages.createdAt }).from(contentLinkPages)
    .where(eq(contentLinkPages.projectId, projectId))
    .orderBy(sql`${contentLinkPages.clicks} desc nulls last`, asc(contentLinkPages.url)).limit(linkPageLimit);
}

async function publishedArticles(db: Reader, projectId: string, address: string) {
  const rows = await db.select({ title: contentArticleVersions.title, slug: contentArticleVersions.slug,
    publishedAt: contentArticles.publishedAt })
    .from(contentArticles).innerJoin(contentArticleVersions, and(eq(contentArticleVersions.articleId, contentArticles.id),
      eq(contentArticleVersions.revision, contentArticles.publishedRevision)))
    .where(and(eq(contentArticles.projectId, projectId), isNotNull(contentArticles.publishedRevision)))
    .orderBy(desc(contentArticles.publishedAt)).limit(linkPageLimit);
  return rows.map(row => ({ url: articleUrl(address, row.slug), title: row.title, publishedAt: row.publishedAt }));
}

// The pages an article can link to: the project's published articles and the pages of the hub left in. A page
// left out of the hub stays out even when it is a published article. A page gone from the sitemaps is not offered.
export async function siteLinks(db: Reader, projectId: string): Promise<SiteLinks> {
  const site = await siteOf(db, projectId);
  const articleAddress = site?.articleAddress ?? null;
  const pages = await linkPages(db, projectId);
  const skip = new Set<string>();
  const candidates: LinkCandidate[] = [];
  const firstSeen = new Map<string, Date>();
  for (const page of pages) {
    const key = pageKey(page.url);
    if (page.excluded && key) skip.add(key);
    if (key) firstSeen.set(key, page.createdAt);
    const offered = !page.excluded && !page.missingSince;
    if (offered) candidates.push({ url: page.url, title: page.title, clicks: page.clicks });
  }
  if (!articleAddress) return { candidates, skip, articleAddress, firstSeen };
  const articles = await publishedArticles(db, projectId, articleAddress);
  // The publication date wins over the date a read of the site first listed the article.
  for (const article of articles) {
    const key = pageKey(article.url);
    if (key && article.publishedAt) firstSeen.set(key, article.publishedAt);
  }
  candidates.unshift(...articles.map(article => ({ url: article.url, title: article.title, clicks: null })));
  return { candidates, skip, articleAddress, firstSeen };
}

function ownAddress(links: SiteLinks, topic: LinkTopic) {
  if (!links.articleAddress || !topic.slug) return null;
  return articleUrl(links.articleAddress, topic.slug);
}

// What the article is about: its query, its title and its section headings.
function topicText(topic: LinkTopic) {
  const headings = [...(topic.markdown ?? '').matchAll(headingLine)].map(match => match[1]!);
  return [topic.keyword ?? '', topic.title, ...headings].join(' ');
}

function skipped(links: SiteLinks, topic: LinkTopic, domain: string) {
  const own = ownAddress(links, topic);
  const base = own ?? 'https://' + domain + '/';
  const skip = new Set([...links.skip, ...linkedPages(topic.markdown ?? '', base)]);
  const ownKey = own ? pageKey(own) : null;
  if (ownKey) skip.add(ownKey);
  return skip;
}

export function suggestionsFor(links: SiteLinks, topic: LinkTopic, domain: string, limit?: number) {
  return suggestLinks(topicText(topic), links.candidates, skipped(links, topic, domain), limit);
}

// The same links, keeping only the pages Pinler came to know after the given time.
export function linksKnownAfter(links: SiteLinks, time: Date): SiteLinks {
  const candidates = links.candidates.filter(page => {
    const key = pageKey(page.url);
    if (!key) return false;
    const seen = links.firstSeen.get(key);
    if (!seen) return false;
    return seen > time;
  });
  return { ...links, candidates };
}

// The domain to hold links against, when the site has a page other than the article itself.
export function linkableDomain(links: SiteLinks, topic: Pick<LinkTopic, 'slug'>, domain: string) {
  const own = ownAddress(links, { ...topic, keyword: null, title: '' });
  const ownKey = own ? pageKey(own) : null;
  const others = links.candidates.some(page => {
    const key = pageKey(page.url);
    if (!key) return false;
    return key !== ownKey && !links.skip.has(key);
  });
  if (!others) return null;
  return domain;
}
