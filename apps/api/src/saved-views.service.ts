import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, inArray, isNotNull, isNull } from 'drizzle-orm';
import { createHash } from 'node:crypto';
import { ResearchDatabase } from './database.js';
import { ResearchService, stableJson, type Page } from './research.service.js';
import { hasMatchingAuditScope } from './audit-history.js';
import { auditScopeFields } from './audit-history.service.js';
import { runs, savedViews } from './schema.js';
import { reportFilters, type CreateViewDto, type ReportName, type UpdateViewDto } from './saved-view-input.js';

type SavedRow = typeof savedViews.$inferSelect;
function visible({ requestHash: _hash, requestKey: _key, ...view }: SavedRow) {
  return view;
}
@Injectable()
export class SavedViewsService {
  constructor(
    @Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly projects: ResearchService
  ) {}
  async list(tenant: string, projectId: string, state: unknown, page: Page) {
    await this.projects.project(tenant, projectId);
    if (state !== undefined && state !== 'active' && state !== 'archived')
      throw new BadRequestException('Select active or archived views.');
    const rows = await this.storage.db
      .select()
      .from(savedViews)
      .where(
        and(
          eq(savedViews.projectId, projectId),
          state === 'archived' ? isNotNull(savedViews.archivedAt) : isNull(savedViews.archivedAt)
        )
      )
      .orderBy(desc(savedViews.updatedAt), desc(savedViews.id))
      .limit(page.limit + 1)
      .offset(page.offset);
    return { ...page, hasMore: rows.length > page.limit, items: rows.slice(0, page.limit).map(visible) };
  }
  private async row(projectId: string, id: string) {
    const [row] = await this.storage.db
      .select()
      .from(savedViews)
      .where(and(eq(savedViews.projectId, projectId), eq(savedViews.id, id)));
    if (!row) throw new NotFoundException('Saved view unavailable.');
    return row;
  }
  private async selections(
    projectId: string,
    domain: string,
    report: ReportName,
    filters: Record<string, string | number>
  ) {
    const ids = [filters.baselineId, filters.currentId].filter((value): value is string => typeof value === 'string');
    if (report !== 'audit-history' || !ids.length) return {};
    const found = await this.storage.db
      .select(auditScopeFields)
      .from(runs)
      .where(
        and(
          eq(runs.projectId, projectId),
          eq(runs.providerId, 'page-audit'),
          eq(runs.capability, 'audit'),
          eq(runs.status, 'completed'),
          inArray(runs.id, ids)
        )
      );
    if (found.length !== new Set(ids).size) throw new NotFoundException('Selected audit unavailable for this project.');
    const baseline = found.find((r) => r.id === filters.baselineId),
      current = found.find((r) => r.id === filters.currentId);
    if (
      baseline &&
      current &&
      (baseline.createdAt >= current.createdAt || !hasMatchingAuditScope(baseline, current, domain))
    )
      throw new BadRequestException('Select an earlier baseline and a later audit with matching recorded scope.');
    const reference = (run: (typeof found)[number] | undefined) =>
      run && { id: run.id, createdAt: run.createdAt, series: run.series };
    return { baseline: reference(baseline), current: reference(current) };
  }
  async get(tenant: string, projectId: string, id: string) {
    const project = await this.projects.project(tenant, projectId);
    const row = await this.row(projectId, id);
    return { ...visible(row), selections: await this.selections(projectId, project.domain, row.report, row.filters) };
  }
  async create(tenant: string, projectId: string, input: CreateViewDto, requestKey: string | null) {
    const project = await this.projects.project(tenant, projectId);
    const filters = reportFilters(input.report, input.filters);
    const selections = await this.selections(projectId, project.domain, input.report, filters);
    const requestHash = requestKey
      ? createHash('sha256')
          .update(stableJson([input.name, input.report, filters]))
          .digest('hex')
      : null;
    const [created] = await this.storage.db
      .insert(savedViews)
      .values({ projectId, name: input.name, report: input.report, filters, requestKey, requestHash })
      .onConflictDoNothing({ target: [savedViews.projectId, savedViews.requestKey] })
      .returning();
    if (created) return { ...visible(created), selections };
    const [prior] = await this.storage.db
      .select()
      .from(savedViews)
      .where(and(eq(savedViews.projectId, projectId), eq(savedViews.requestKey, requestKey!)));
    if (!prior || prior.requestHash !== requestHash)
      throw new ConflictException('This request key was already used for another saved view.');
    return {
      ...visible(prior),
      selections: await this.selections(projectId, project.domain, prior.report, prior.filters)
    };
  }
  async update(tenant: string, projectId: string, id: string, input: UpdateViewDto) {
    const project = await this.projects.project(tenant, projectId);
    if ([input.name, input.report, input.filters, input.archived].every((v) => v === undefined))
      throw new BadRequestException('Choose a saved view change.');
    const stored = await this.row(projectId, id);
    if (stored.revision !== input.revision)
      throw new ConflictException('This saved view changed. Reload it before saving.');
    const report = input.report ?? stored.report;
    const filters = reportFilters(report, input.filters ?? stored.filters);
    const selections = await this.selections(projectId, project.domain, report, filters);
    const now = new Date();
    const [updated] = await this.storage.db
      .update(savedViews)
      .set({
        name: input.name ?? stored.name,
        report,
        filters,
        revision: stored.revision + 1,
        updatedAt: now,
        archivedAt:
          input.archived === undefined ? stored.archivedAt : input.archived ? (stored.archivedAt ?? now) : null
      })
      .where(and(eq(savedViews.id, id), eq(savedViews.projectId, projectId), eq(savedViews.revision, stored.revision)))
      .returning();
    if (!updated) throw new ConflictException('This saved view changed. Reload it before saving.');
    return { ...visible(updated), selections };
  }
}
