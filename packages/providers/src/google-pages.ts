import { askSearchConsole, connectedProperty, propertyCoversUrl, type InspectionOptions } from './google-inspection.js';
import { num, rows } from './vendor-utils.js';

const rowLimit = 500;
const prefixRowLimit = 1000;

export interface SearchPage {
  url: string;
  clicks: number;
  impressions: number;
}

export interface DateRange {
  startDate: string;
  endDate: string;
}

export function searchAnalyticsEndpoint(siteUrl: string) {
  return 'https://www.googleapis.com/webmasters/v3/sites/' + encodeURIComponent(siteUrl) + '/searchAnalytics/query';
}

function pageAddress(value: unknown) {
  if (typeof value !== 'string') return undefined;
  const address = URL.parse(value);
  if (!address) return undefined;
  const web = address.protocol === 'https:' || address.protocol === 'http:';
  const signedIn = Boolean(address.username || address.password);
  if (!web || signedIn) return undefined;
  address.hash = '';
  return address;
}

interface PageReport { pages: SearchPage[]; rows: number }

// The pages of the connected property that Google showed in the range, most clicked first.
export async function searchConsolePages(credentials: Record<string, string>, range: DateRange,
  options: InspectionOptions = {}): Promise<SearchPage[]> {
  const report = await pageReport(credentials, range, { rowLimit }, options);
  return report.pages;
}

// Every page whose address starts with the prefix, such as the articles under /blog/. A page Google never showed in
// the range has no row, so it had no clicks, as long as the report was not cut at its row limit.
export async function searchConsolePagesUnder(credentials: Record<string, string>, range: DateRange, prefix: string,
  options: InspectionOptions = {}) {
  const filter = { dimension: 'page', operator: 'contains', expression: prefix };
  const report = await pageReport(credentials, range, { rowLimit: prefixRowLimit,
    dimensionFilterGroups: [{ filters: [filter] }] }, options);
  const pages = report.pages.filter(page => page.url.startsWith(prefix));
  const complete = report.rows < prefixRowLimit;
  return { pages, complete };
}

async function pageReport(credentials: Record<string, string>, range: DateRange, query: Record<string, unknown>,
  options: InspectionOptions): Promise<PageReport> {
  const access = connectedProperty(credentials);
  const answer = await askSearchConsole(access, {
    endpoint: searchAnalyticsEndpoint(access.siteUrl),
    body: { startDate: range.startDate, endDate: range.endDate, dimensions: ['page'], type: 'web', ...query },
    rejected: 'Search Console did not accept the page report request for ' + access.siteUrl + '.',
    limit: 'Search Console reached its report limit for ' + access.siteUrl + ' for now.',
  }, options);
  const found = rows(answer.rows);
  const pages = new Map<string, SearchPage>();
  for (const row of found) {
    const keys = Array.isArray(row.keys) ? row.keys : [];
    const address = pageAddress(keys[0]);
    if (!address) continue;
    if (!propertyCoversUrl(access.property, address)) continue;
    if (pages.has(address.href)) continue;
    pages.set(address.href, { url: address.href, clicks: num(row.clicks) ?? 0, impressions: num(row.impressions) ?? 0 });
  }
  const sorted = [...pages.values()].sort((a, b) => b.clicks - a.clicks);
  return { pages: sorted, rows: found.length };
}
