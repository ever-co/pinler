export interface HistoricalAudit {
  id: string;
  createdAt: string;
  status: 'queued' | 'running' | 'completed' | 'failed';
  scope: {
    startUrl: string | null;
    discovery: 'links' | 'snapshot' | 'sitemaps';
    sitemapUrl: string | null;
    pageLimit: number | null;
    series: string;
  };
  coverage: 'snapshot' | 'recorded-scope' | 'partial' | 'unreported' | 'unavailable';
  reasons: string[];
  inspected: number | null;
  unavailable: number | null;
  remaining: number | null;
  findings: number | null;
}
export interface AuditHistoryPage {
  items: HistoricalAudit[];
  hasMore: boolean;
}
export type AuditDates = { from: string; to: string };
export interface CampaignAudit {
  runId: string;
  createdAt: string;
  status: HistoricalAudit['status'];
  coverage: HistoricalAudit['coverage'];
  inspectedPages: number | null;
  findingCount: number | null;
  comparison: {
    baselineRunId: string;
    comparablePages: number;
    newlyReported: number | null;
    noLongerReported: number | null;
    unknown: number | null;
  } | null;
}
export interface AuditCampaignPage {
  anchorRunId: string;
  scope: HistoricalAudit['scope'];
  limit: number;
  offset: number;
  hasMore: boolean;
  items: CampaignAudit[];
}
export function campaignHref(base: string, anchor: string, dates: AuditDates, offset = 0, view?: string) {
  const query = new URLSearchParams({ campaign: anchor });
  if (dates.from) query.set('from', dates.from);
  if (dates.to) query.set('to', dates.to);
  if (offset) query.set('offset', String(offset));
  if (view) query.set('view', view);
  return base + '/audit-history?' + query;
}
export interface AuditComparison {
  baseline: HistoricalAudit;
  current: HistoricalAudit;
  totalPages: number;
  pages: {
    url: string;
    baseline: 'inspected' | 'unavailable' | 'unobserved' | 'discovered';
    current: 'inspected' | 'unavailable' | 'unobserved' | 'discovered';
    findings: {
      key: string;
      title: string;
      reason: string | null;
      state: 'both' | 'newly-reported' | 'no-longer-reported' | 'unknown';
      baselineEvidence: number[];
      currentEvidence: number[];
    }[];
  }[];
}
export const coverageLabel = {
  snapshot: 'HTML snapshot',
  'recorded-scope': 'Recorded scope inspected',
  partial: 'Partial coverage',
  unreported: 'Coverage unreported',
  unavailable: 'No completed coverage'
};
export const methodLabel = { snapshot: 'Saved HTML', links: 'Link discovery', sitemaps: 'Sitemap discovery' };
export const auditDate = (value: string) =>
  new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'medium', timeZone: 'UTC' }).format(new Date(value)) +
  ' UTC';
