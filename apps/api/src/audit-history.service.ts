import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, gte, inArray, lt, sql } from 'drizzle-orm';
import { runs } from './schema.js';
import { ResearchDatabase } from './database.js';
import { ResearchService, type Page } from './research.service.js';
import { auditRecord, comparePage, hasMatchingAuditScope } from './audit-history.js';

// Omit captured HTML from reads. The report uses only scope selectors and stored evidence.
export const auditScopeFields = {
  id: runs.id,
  createdAt: runs.createdAt,
  series: runs.series,
  snapshot: sql<boolean>`jsonb_typeof(${runs.input}->'html') = 'string'`,
  start: sql<string | null>`${runs.input}->>'url'`,
  discovery: sql<string | null>`${runs.input}->>'discovery'`,
  sitemapUrl: sql<string | null>`${runs.input}->>'sitemapUrl'`,
  limit: sql<string | null>`${runs.input}->>'maxPages'`
};
export const auditEvidenceFields = {
  ...auditScopeFields,
  status: runs.status,
  observations: runs.observations,
  recommendations: runs.recommendations
};
export function projectAudits(projectId: string) {
  return and(eq(runs.projectId, projectId), eq(runs.providerId, 'page-audit'), eq(runs.capability, 'audit'));
}
function dateBoundary(raw: unknown, inclusiveEnd = false) {
  if (raw === undefined) return undefined;
  if (typeof raw !== 'string' || !/^(?!0000)\d{4}-\d{2}-\d{2}$/.test(raw))
    throw new BadRequestException('Use a UTC date in YYYY-MM-DD format.');
  const stamp = new Date(raw + 'T00:00:00Z');
  if (!Number.isFinite(stamp.getTime()) || stamp.toISOString().slice(0, 10) !== raw)
    throw new BadRequestException('Invalid UTC date.');
  return new Date(stamp.getTime() + (inclusiveEnd ? 86400000 : 0));
}

export function auditDateWindow(from: unknown, to: unknown) {
  const start = dateBoundary(from), end = dateBoundary(to, true);
  if (start && end && start >= end)
    throw new BadRequestException('The end date must follow or equal the start date.');
  return and(start && gte(runs.createdAt, start), end && lt(runs.createdAt, end));
}

@Injectable()
export class AuditHistoryService {
  constructor(
    @Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService
  ) {}

  async history(tenant: string, projectId: string, from: unknown, to: unknown, page: Page) {
    const project = await this.research.project(tenant, projectId);
    const rows = await this.storage.db
      .select(auditEvidenceFields)
      .from(runs)
      .where(and(projectAudits(projectId), auditDateWindow(from, to)))
      .orderBy(desc(runs.createdAt), desc(runs.id))
      .limit(page.limit + 1)
      .offset(page.offset);
    return {
      ...page,
      hasMore: rows.length > page.limit,
      items: rows.slice(0, page.limit).map((row) => auditRecord(row, project.domain).summary)
    };
  }

  async comparison(tenant: string, projectId: string, baselineId: string, currentId: string, page: Page) {
    const project = await this.research.project(tenant, projectId);
    const rows = await this.storage.db
      .select(auditEvidenceFields)
      .from(runs)
      .where(and(projectAudits(projectId), inArray(runs.id, [baselineId, currentId])));
    const before = rows.find((r) => r.id === baselineId),
      after = rows.find((r) => r.id === currentId);
    if (!before || !after) throw new NotFoundException('Audit run unavailable for this project.');
    if (before.status !== 'completed' || after.status !== 'completed')
      throw new ConflictException('Both audits must be completed.');
    if (before.createdAt >= after.createdAt)
      throw new ConflictException('Select an earlier baseline and a later audit.');
    if (!hasMatchingAuditScope(before, after, project.domain))
      throw new ConflictException('These audit runs have different recorded scopes.');
    const baseline = auditRecord(before, project.domain),
      current = auditRecord(after, project.domain);
    const urls = [...new Set([...baseline.pages.keys(), ...current.pages.keys()])].sort();
    return {
      baseline: baseline.summary,
      current: current.summary,
      ...page,
      totalPages: urls.length,
      pages: urls
        .slice(page.offset, page.offset + page.limit)
        .map((url) => comparePage(url, baseline.pages.get(url), current.pages.get(url)))
    };
  }
}
