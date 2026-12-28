import { auditRecord, auditScope, comparePage, type AuditRecord } from './audit-history.js';

type ScopeInput = Parameters<typeof auditScope>[0];
type Archive = ReturnType<typeof auditRecord>;

export function hasRecordedCampaignScope(row: ScopeInput, domain: string) {
  const scope = auditScope(row, domain);
  const usesSitemap = row.discovery === 'sitemaps' || row.sitemapUrl !== null;
  return Boolean(row.series.trim() && scope.startUrl && scope.pageLimit !== null
    && (row.discovery === null || row.discovery === 'links' || row.discovery === 'sitemaps')
    && (row.sitemapUrl === null || scope.sitemapUrl)
    && !(usesSitemap && (row.snapshot || row.discovery === 'links')));
}

export function compareCampaignAudits(baseline: Archive, current: Archive) {
  let comparablePages = 0, newlyReported = 0, noLongerReported = 0, unknown = 0;
  const urls = new Set([...baseline.pages.keys(), ...current.pages.keys()]);
  for (const url of urls) {
    const before = baseline.pages.get(url), after = current.pages.get(url);
    if (before?.inspected && after?.inspected && [...before.checks.keys()].some(key => after.checks.has(key))) {
      comparablePages++;
    }
    for (const finding of comparePage(url, before, after).findings) {
      if (finding.state === 'newly-reported') newlyReported++;
      else if (finding.state === 'no-longer-reported') noLongerReported++;
      else if (finding.state === 'unknown') unknown++;
    }
  }
  return {
    baselineRunId: baseline.summary.id, comparablePages,
    newlyReported: comparablePages ? newlyReported : null,
    noLongerReported: comparablePages ? noLongerReported : null,
    unknown: unknown > 0 || comparablePages > 0 ? unknown : null
  };
}

type CampaignRun = Pick<AuditRecord, 'id' | 'status' | 'createdAt'>;
export function campaignItem(row: CampaignRun, current?: Archive, baseline?: Archive) {
  return {
    runId: row.id, createdAt: row.createdAt, status: row.status,
    inspectedPages: current?.summary.inspected ?? null, findingCount: current?.summary.findings ?? null,
    coverage: current?.summary.coverage ?? 'unavailable',
    comparison: baseline && current ? compareCampaignAudits(baseline, current) : null,
  };
}
