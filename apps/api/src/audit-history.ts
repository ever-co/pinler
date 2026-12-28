import type { Observation, Recommendation, RunStatus } from './schema.js';
import { maxAuditPages } from '@ever-pinler/plugin-sdk';

export type AuditRecord = {
  id: string;
  series: string;
  createdAt: Date;
  status: RunStatus;
  snapshot: boolean;
  start: string | null;
  discovery: string | null;
  sitemapUrl: string | null;
  limit: string | null;
  observations: Observation[];
  recommendations: Recommendation[];
};
type Check = { kind: string; label: string; rule?: unknown; scope?: string; comparable: boolean };
type Finding = { title: string; checks: Map<string, Check>; evidence: Set<number>; pageScoped: boolean };
type Page = {
  inspected: boolean;
  attempted: boolean;
  discovered: boolean;
  checks: Map<string, number[]>;
  findings: Map<string, Finding>;
};
function checkFor(o: Observation): Check {
  const scope = o.details?.comparisonScope;
  return { kind: o.kind, label: o.label, rule: o.details?.rule,
    scope: typeof scope === 'string' ? scope : undefined, comparable: o.details?.comparable !== false };
}
const keyFor = (o: Check) => JSON.stringify([o.kind, o.label, o.rule ?? null, ...(o.scope === undefined ? [] : [o.scope])]);
function urlFor(raw: unknown) {
  if (typeof raw !== 'string') return null;
  try {
    const url = new URL(raw);
    if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password) return null;
    url.hash = '';
    return url.href;
  } catch {
    return null;
  }
}

type ScopeInput = Pick<AuditRecord, 'series' | 'snapshot' | 'start' | 'discovery' | 'limit' | 'sitemapUrl'>;
export function auditScope(row: ScopeInput, domain: string) {
  const discovery = row.snapshot ? 'snapshot' : row.discovery === 'sitemaps' || row.sitemapUrl ? 'sitemaps' : 'links';
  const selectedLimit = row.snapshot ? 1 : Number(row.limit ?? 1);
  return {
    startUrl: urlFor(row.start || 'https://' + domain),
    discovery,
    pageLimit: Number.isInteger(selectedLimit) && selectedLimit >= 1 && selectedLimit <= maxAuditPages ? selectedLimit : null,
    sitemapUrl: urlFor(row.sitemapUrl),
    series: row.series
  };
}

export function hasMatchingAuditScope(baseline: ScopeInput, current: ScopeInput, domain: string) {
  return (
    !!baseline.series &&
    baseline.series === current.series &&
    JSON.stringify(auditScope(baseline, domain)) === JSON.stringify(auditScope(current, domain))
  );
}

export function auditRecord(row: AuditRecord, domain: string) {
  const pages = new Map<string, Page>();
  function pageFor(url: string) {
    let page = pages.get(url);
    if (!page) {
      page = { inspected: false, attempted: false, discovered: false, checks: new Map(), findings: new Map() };
      pages.set(url, page);
    }
    return page;
  }
  const scope = auditScope(row, domain);
  const { discovery } = scope;
  const finished = row.status === 'completed';
  const pageCoverage = row.observations.find((o) => o.kind === 'audit-coverage')?.details;
  const sitemap = row.observations.find((o) => o.kind === 'sitemap-coverage');
  if (Array.isArray(sitemap?.details?.discoveredPages)) {
    for (const page of sitemap.details.discoveredPages) {
      const url = urlFor(page?.url);
      if (url) pageFor(url).discovered = true;
    }
  }
  const reasons: string[] = [];
  for (const source of [pageCoverage?.reasons, sitemap?.details?.reasons]) {
    if (Array.isArray(source)) for (const item of source) if (typeof item === 'string') reasons.push(item);
  }
  for (const raw of Array.isArray(pageCoverage?.inspectedUrls) ? pageCoverage.inspectedUrls : []) {
    const url = urlFor(raw);
    if (url) pageFor(url).inspected = true;
  }
  for (const attempt of Array.isArray(pageCoverage?.attempts) ? pageCoverage.attempts : []) {
    const url = urlFor(attempt?.finalUrl || attempt?.requestedUrl);
    if (url) pageFor(url).attempted = true;
  }
  row.observations.forEach((observation, index) => {
    const url = urlFor(observation.url);
    if (!url || ['sitemap-document', 'sitemap-coverage', 'audit-coverage'].includes(observation.kind)) return;
    const page = pageFor(url);
    if (observation.kind === 'audit' && observation.label === 'Page title') page.inspected = true;
    if (observation.kind === 'collection-error' || observation.kind === 'audit') page.attempted = true;
    if (observation.details?.comparable === false) return;
    const key = keyFor(checkFor(observation));
    page.checks.set(key, [...(page.checks.get(key) ?? []), index]);
  });
  for (const rec of row.recommendations) {
    const details = new Map<string, { checks: Map<string, Check>; evidence: Set<number> }>();
    for (const index of rec.evidence) {
      const o = row.observations[index];
      const url = urlFor(o?.url);
      if (!o || !url || !pages.has(url) || !Number.isInteger(index)) continue;
      const entry = details.get(url) ?? { checks: new Map(), evidence: new Set() };
      const check = checkFor(o);
      entry.checks.set(keyFor(check), check);
      entry.evidence.add(index);
      details.set(url, entry);
    }
    for (const [url, part] of details) {
      const key = JSON.stringify([rec.title, [...part.checks.keys()].sort()]);
      const page = pages.get(url)!;
      const existing = page.findings.get(key);
      const pageScoped = details.size === 1 && part.evidence.size === new Set(rec.evidence).size;
      if (existing) {
        existing.pageScoped = existing.pageScoped && pageScoped;
        for (const id of part.evidence) existing.evidence.add(id);
      } else page.findings.set(key, { title: rec.title, pageScoped, ...part });
    }
  }
  const queued = pageCoverage?.remaining;
  const knownRemaining = typeof queued === 'number' && Number.isSafeInteger(queued) && queued >= 0 ? queued : null;
  const failedAttempt =
    Array.isArray(pageCoverage?.attempts) &&
    pageCoverage.attempts.some((attempt) => !['inspected', 'already inspected'].includes(attempt?.outcome));
  const reported =
    !!pageCoverage &&
    Array.isArray(pageCoverage.attempts) &&
    Array.isArray(pageCoverage.inspectedUrls) &&
    Array.isArray(pageCoverage.reasons) &&
    knownRemaining !== null;
  const recordedPages = [...pages.values()];
  const inspected = recordedPages.filter((p) => p.inspected).length;
  const countsRecorded = finished && (reported || recordedPages.some((page) => page.inspected || page.attempted));
  const incomplete =
    failedAttempt ||
    reasons.length > 0 ||
    (knownRemaining ?? 0) > 0 ||
    sitemap?.value === 'unavailable' ||
    sitemap?.value === 'partial';
  let coverage = 'unreported';
  if (!finished) coverage = 'unavailable';
  else if (discovery === 'snapshot' && inspected === 1) coverage = 'snapshot';
  else if (reported && incomplete) coverage = 'partial';
  else if (reported && (discovery === 'links' || sitemap?.value === 'complete')) coverage = 'recorded-scope';
  return {
    pages,
    summary: {
      id: row.id,
      createdAt: row.createdAt,
      status: row.status,
      scope,
      coverage,
      reasons,
      inspected: countsRecorded ? inspected : null,
      unavailable: countsRecorded ? recordedPages.filter((p) => p.attempted && !p.inspected).length : null,
      remaining: finished ? knownRemaining : null,
      findings: countsRecorded ? recordedPages.reduce((sum, p) => sum + p.findings.size, 0) : null
    }
  };
}

function comparableChecks(other: Page | undefined, finding: Finding): number[] {
  if (!other?.inspected || !finding.pageScoped) return [];
  const indexes: number[] = [];
  for (const [key, check] of finding.checks) {
    if (!check.comparable) return [];
    const evidence = other.checks.get(key);
    if (!evidence?.length) return [];
    indexes.push(...evidence);
  }
  return indexes;
}
function pageState(page?: Page) {
  return page?.inspected
    ? 'inspected'
    : page?.attempted
      ? 'unavailable'
      : page?.discovered
        ? 'discovered'
        : 'unobserved';
}
export function comparePage(url: string, before?: Page, after?: Page) {
  const keys = new Set([...(before?.findings.keys() ?? []), ...(after?.findings.keys() ?? [])]);
  const findings = [...keys].map((key) => {
    const previous = before?.findings.get(key),
      current = after?.findings.get(key);
    const baselineEvidence = previous
      ? [...previous.evidence]
      : after?.inspected
        ? comparableChecks(before, current!)
        : [];
    const currentEvidence = current
      ? [...current.evidence]
      : before?.inspected
        ? comparableChecks(after, previous!)
        : [];
    const state =
      previous && current
        ? 'both'
        : previous && currentEvidence.length
          ? 'no-longer-reported'
          : current && baselineEvidence.length
            ? 'newly-reported'
            : 'unknown';
    let reason: string | null = null;
    if (state === 'unknown') {
      if (!before?.inspected) reason = 'Baseline HTML coverage is unavailable for this page.';
      else if (!after?.inspected) reason = 'Current HTML coverage is unavailable for this page.';
      else if (!(current ?? previous)!.pageScoped) reason = 'This finding depends on evidence beyond this page.';
      else
        reason = previous
          ? 'The current audit lacks a matching check observation.'
          : 'The baseline audit lacks a matching check observation.';
    }
    return { key, title: (current ?? previous)!.title, state, reason, baselineEvidence, currentEvidence };
  });
  return { url, baseline: pageState(before), current: pageState(after), findings };
}
