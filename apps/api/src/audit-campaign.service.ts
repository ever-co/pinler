import { ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, inArray, sql, type SQL } from 'drizzle-orm';
import { auditRecord, auditScope, hasMatchingAuditScope, type AuditRecord } from './audit-history.js';
import { auditDateWindow, auditEvidenceFields, auditScopeFields, projectAudits } from './audit-history.service.js';
import { campaignItem, hasRecordedCampaignScope } from './audit-campaign.js';
import { ResearchDatabase } from './database.js';
import { ResearchService, type Page } from './research.service.js';
import { runs } from './schema.js';

const selectors = {
  ...auditScopeFields, status: runs.status,
  validTypes: sql<boolean>`jsonb_typeof(${runs.input}) = 'object'
    and coalesce(jsonb_typeof(${runs.input}->'url'), 'string') = 'string'
    and coalesce(jsonb_typeof(${runs.input}->'html'), 'string') = 'string'
    and coalesce(jsonb_typeof(${runs.input}->'discovery'), 'string') = 'string'
    and coalesce(jsonb_typeof(${runs.input}->'sitemapUrl'), 'string') = 'string'
    and coalesce(jsonb_typeof(${runs.input}->'maxPages'), 'number') in ('number', 'string')`,
};
type RunHeader = Pick<AuditRecord, 'id' | 'status' | 'createdAt'>;
const chunkSize = 128;

@Injectable()
export class AuditCampaignService {
  constructor(
    @Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
  ) {}

  async report(tenant: string, projectId: string, anchorRunId: string, from: unknown, to: unknown, page: Page) {
    const project = await this.research.project(tenant, projectId);
    const window = auditDateWindow(from, to);
    const projectFilter = projectAudits(projectId);
    return this.storage.db.transaction(async tx => {
      const [anchor] = await tx.select(selectors).from(runs).where(and(projectFilter, eq(runs.id, anchorRunId)));
      if (!anchor) throw new NotFoundException('Audit run unavailable for this project.');
      const domain = project.domain;
      if (!anchor.validTypes || !hasRecordedCampaignScope(anchor, domain))
        throw new ConflictException('The selected audit has no unambiguous recorded scope.');

      const items: RunHeader[] = [];
      const pending: RunHeader[] = [];
      const baselines = new Map<string, string>();
      let matched = 0, hasMore = false;
      let cursor: SQL | undefined;
      // Normalize URLs with the same WHATWG rules as pairwise reports. Only load selectors
      // until the requested page, its lookahead and the earliest necessary baseline are known.
      while (true) {
        const batch = await tx.select({ ...selectors, exactTime: sql<string>`${runs.createdAt}::text` })
          .from(runs).where(and(projectFilter, eq(runs.series, anchor.series), window, cursor))
          .orderBy(desc(runs.createdAt), desc(runs.id)).limit(chunkSize);
        for (const row of batch) {
          if (!row.validTypes || !hasRecordedCampaignScope(row, domain) || !hasMatchingAuditScope(anchor, row, domain)) continue;
          if (row.status === 'completed') {
            // Rows with the same public timestamp cannot be compared by the pairwise report.
            while (pending.length && pending[0].createdAt > row.createdAt) {
              baselines.set(pending.shift()!.id, row.id);
            }
          }
          if (matched++ < page.offset) continue;
          if (items.length < page.limit) {
            items.push(row);
            if (row.status === 'completed') pending.push(row);
          } else hasMore = true;
          if (hasMore && !pending.length) break;
        }
        if (batch.length < chunkSize || (hasMore && !pending.length)) break;
        const last = batch[batch.length - 1];
        // Preserve database microseconds when traversing tied/millisecond-truncated timestamps.
        cursor = sql`(${runs.createdAt}, ${runs.id}) < (${last.exactTime}::timestamptz, ${last.id}::uuid)`;
      }

      const evidenceIds = new Set([...items.filter(r => r.status === 'completed').map(r => r.id), ...baselines.values()]);
      const evidence = evidenceIds.size ? await tx.select(auditEvidenceFields).from(runs)
        .where(and(projectFilter, inArray(runs.id, [...evidenceIds]))) : [];
      const archive = new Map(evidence.map(row => [row.id, auditRecord(row, domain)]));
      return {
        anchorRunId, scope: auditScope(anchor, domain), ...page, hasMore,
        items: items.map(row => {
          const baseline = baselines.get(row.id);
          return campaignItem(row, archive.get(row.id), baseline ? archive.get(baseline) : undefined);
        }),
      };
    }, { isolationLevel: 'repeatable read', accessMode: 'read only' });
  }
}
