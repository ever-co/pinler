export type LinkPageSource = 'sitemap' | 'search-console' | 'manual';
export interface LinkPage {
  id: string;
  url: string;
  title: string | null;
  source: LinkPageSource;
  clicks: number | null;
  impressions: number | null;
  excluded: boolean;
  missingSince: string | null;
  seenAt: string;
  createdAt: string;
  updatedAt: string;
}

interface LinkChanges {
  added: number;
  missing: number;
  returned: number;
}

export interface LinkRefresh extends LinkChanges {
  pages: number;
  sitemaps: { found: number; notes: string[] };
  searchConsole: { connected: boolean; found: number; articles: number; notes: string[] };
  refreshedAt: string;
}

export interface LinkRefreshRecord extends LinkChanges {
  id: string;
  trigger: 'manual' | 'scheduled';
  sitemapPages: number;
  searchPages: number;
  notes: string[];
  createdAt: string;
}

export interface ArticleToLink {
  articleId: string;
  title: string;
  slug: string;
  url: string | null;
  publishedAt: string;
  pages: LinkSuggestion[];
}

export interface ArticleLosingClicks {
  articleId: string;
  title: string;
  slug: string;
  url: string;
  publishedAt: string | null;
  clicks: number;
  impressions: number;
  previousClicks: number;
  previousImpressions: number;
  readAt: string;
}

export interface ContentUpdates {
  newerPages: ArticleToLink[];
  losingClicks: ArticleLosingClicks[];
}

export const linkRefreshPeriods = [[0, 'Never'], [7, 'Every week'], [30, 'Every month']] as const;

export interface LinkSuggestion {
  url: string;
  title: string | null;
  clicks: number | null;
  shared: string[];
}

const sourceLabels: Record<LinkPageSource, string> = {
  sitemap: 'Found in the sitemaps',
  'search-console': 'Found in Search Console',
  manual: 'Added by hand',
};

function counted(count: number, one: string, many: string) {
  if (count === 1) return '1 ' + one;
  return count + ' ' + many;
}

// A page without a name reads as its address without the scheme.
export function pageName(page: Pick<LinkPage, 'url' | 'title'>) {
  if (page.title) return page.title;
  const address = URL.parse(page.url);
  if (!address) return page.url;
  return address.host + address.pathname + address.search;
}

function foundLine(page: LinkPage) {
  const found = sourceLabels[page.source];
  if (page.clicks === null) return found + '.';
  return found + ', ' + counted(page.clicks, 'click', 'clicks') + ' from Google in four weeks.';
}

function day(value: string) {
  return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' }).format(new Date(value));
}

function moment(value: string) {
  return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(value));
}

// Only pages first found in the sitemaps are marked gone, so where it was found goes without saying.
export function pageLine(page: LinkPage) {
  const parts = [];
  if (page.excluded) parts.push('Left out.');
  if (page.missingSince) parts.push('Not in the sitemaps since ' + day(page.missingSince) + ', so not suggested.');
  if (!page.missingSince) parts.push(foundLine(page));
  return parts.join(' ');
}

export function changesLine(changes: LinkChanges) {
  const parts = [];
  if (changes.added) parts.push(counted(changes.added, 'new page', 'new pages'));
  if (changes.missing) parts.push(counted(changes.missing, 'page', 'pages') + ' no longer in the sitemaps');
  if (changes.returned) parts.push(counted(changes.returned, 'page', 'pages') + ' back in the sitemaps');
  if (!parts.length) return 'No change in the list.';
  return parts.join(', ') + '.';
}

export function refreshLine(result: LinkRefresh) {
  const sitemaps = 'Found ' + counted(result.sitemaps.found, 'page', 'pages') + ' in the sitemaps';
  const total = ' The list has ' + counted(result.pages, 'page', 'pages') + '. ' + changesLine(result);
  if (!result.searchConsole.connected) return sitemaps + '.' + total;
  return sitemaps + ' and ' + result.searchConsole.found + ' in Search Console.' + total;
}

export function lastReadLine(record: LinkRefreshRecord) {
  let read = 'Last read ' + moment(record.createdAt);
  if (record.trigger === 'scheduled') read += ' on the schedule';
  return read + '. ' + changesLine(record);
}

export function nextReadLine(days: number, dueAt: string | null) {
  if (days <= 0 || !dueAt) return null;
  return 'Next read on ' + day(dueAt) + '.';
}

export function publishedLine(article: { publishedAt: string | null }) {
  if (!article.publishedAt) return null;
  return 'Published ' + day(article.publishedAt) + '.';
}

export function newerPagesLine(pages: LinkSuggestion[]) {
  return 'It could link to ' + counted(pages.length, 'page', 'pages') + ' found after it went out:';
}

export interface ArticleToUpdate {
  articleId: string;
  title: string;
  url: string | null;
  publishedAt: string | null;
  pages: LinkSuggestion[];
  clicks: ArticleLosingClicks | null;
}

// An article in both lists shows once. Falling clicks come first, the largest fall first, then the oldest articles.
export function articlesToUpdate(updates: ContentUpdates) {
  const articles = new Map<string, ArticleToUpdate>();
  for (const entry of updates.losingClicks) {
    articles.set(entry.articleId, { articleId: entry.articleId, title: entry.title, url: entry.url,
      publishedAt: entry.publishedAt, pages: [], clicks: entry });
  }
  for (const entry of updates.newerPages) {
    const listed = articles.get(entry.articleId);
    if (listed) {
      listed.pages = entry.pages;
      continue;
    }
    articles.set(entry.articleId, { articleId: entry.articleId, title: entry.title, url: entry.url,
      publishedAt: entry.publishedAt, pages: entry.pages, clicks: null });
  }
  return [...articles.values()];
}

export function losingLine(article: ArticleLosingClicks) {
  return counted(article.clicks, 'click', 'clicks') + ' from Google in the last four weeks, '
    + article.previousClicks + ' the four weeks before.';
}

export function refreshNotes(result: LinkRefresh) {
  return [...result.sitemaps.notes, ...result.searchConsole.notes];
}

// Ready to paste into the article where the link helps the reader.
export function markdownLink(suggestion: LinkSuggestion) {
  return '[' + pageName(suggestion) + '](' + suggestion.url + ')';
}

export function sharedLine(suggestion: LinkSuggestion) {
  return 'Shares ' + suggestion.shared.map(word => '"' + word + '"').join(', ') + '.';
}
