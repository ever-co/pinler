import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { createHash, randomBytes, randomUUID } from 'node:crypto';
import { and, desc, eq, gt, inArray, isNull, sql, type SQL } from 'drizzle-orm';
import { citationBuckets, type CitationBucket } from '@ever-pinler/plugin-sdk';
import { ResearchDatabase } from './database.js';
import { agencyReports, agencySources, projects } from './schema.js';
import { ResearchService, type Page } from './research.service.js';
import { classifiedAnswers } from './citation-dataset.js';

const dataset = 'answer-citation-evidence';
const sourceLimit = 20;
type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
const digest = (token: string) => createHash('sha256').update(token).digest('hex');
const expiresAfter = (hours: number) => new Date(Date.now() + hours * 3_600_000);
const reportFields = {
  id: agencyReports.id,
  title: agencyReports.title,
  createdAt: agencyReports.createdAt,
  inviteExpiresAt: agencyReports.inviteExpiresAt,
  shareExpiresAt: agencyReports.shareExpiresAt,
};
const sourceFields = {
  approvalId: agencySources.approvalId,
  label: agencySources.label,
  dataset: agencySources.dataset,
  approvedAt: agencySources.approvedAt,
};

@Injectable()
export class AgencyReports {
  constructor(
    @Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
  ) {}

  async create(tenant: string, projectId: string, title: string) {
    await this.research.project(tenant, projectId);
    const [report] = await this.storage.db
      .insert(agencyReports)
      .values({ ownerTenant: tenant, ownerProjectId: projectId, title })
      .returning(reportFields);
    return report;
  }
  async list(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    return this.storage.db
      .select(reportFields)
      .from(agencyReports)
      .where(and(eq(agencyReports.ownerTenant, tenant), eq(agencyReports.ownerProjectId, projectId)))
      .orderBy(desc(agencyReports.createdAt), agencyReports.id)
      .limit(page.limit)
      .offset(page.offset);
  }
  private async lockReport(tx: Transaction, tenant: string, projectId: string, reportId: string) {
    const [r] = await tx
      .select(reportFields)
      .from(agencyReports)
      .innerJoin(
        projects,
        and(eq(projects.id, agencyReports.ownerProjectId), eq(projects.tenant, agencyReports.ownerTenant)),
      )
      .where(and(eq(agencyReports.id, reportId), eq(projects.id, projectId), eq(projects.tenant, tenant)))
      .for('update', { of: agencyReports });
    if (!r) throw new NotFoundException('Agency report was not found.');
    return r;
  }
  async invite(tenant: string, projectId: string, reportId: string) {
    return this.storage.db.transaction(async (tx) => {
      await this.lockReport(tx, tenant, projectId, reportId);
      const token = 'pinv_' + randomBytes(32).toString('base64url');
      const expiresAt = expiresAfter(7 * 24);
      await tx
        .update(agencyReports)
        .set({ inviteHash: digest(token), inviteExpiresAt: expiresAt })
        .where(eq(agencyReports.id, reportId));
      return { token, expiresAt };
    });
  }
  async revokeLink(tenant: string, projectId: string, reportId: string, type: 'invite' | 'share') {
    return this.storage.db.transaction(async (tx) => {
      await this.lockReport(tx, tenant, projectId, reportId);
      const changes =
        type === 'invite'
          ? { inviteHash: null, inviteExpiresAt: null }
          : { shareHash: null, shareExpiresAt: null, shareSources: [] };
      await tx.update(agencyReports).set(changes).where(eq(agencyReports.id, reportId));
      return { revoked: true };
    });
  }
  private async invitation(tx: Transaction, code: string) {
    const [report] = await tx
      .select({
        id: agencyReports.id,
        title: agencyReports.title,
        ownerDomain: projects.domain,
        expiresAt: agencyReports.inviteExpiresAt,
      })
      .from(agencyReports)
      .innerJoin(
        projects,
        and(eq(projects.id, agencyReports.ownerProjectId), eq(projects.tenant, agencyReports.ownerTenant)),
      )
      .where(and(eq(agencyReports.inviteHash, digest(code)), gt(agencyReports.inviteExpiresAt, sql`now()`)))
      .for('update', { of: agencyReports });
    if (!report) throw new NotFoundException('Source invitation is unavailable.');
    return report;
  }
  async preview(tenant: string, projectId: string, code: string) {
    await this.research.project(tenant, projectId);
    return this.storage.db.transaction(async (tx) => ({ ...(await this.invitation(tx, code)), dataset }));
  }
  async approve(tenant: string, projectId: string, reportId: string, code: string, label: string) {
    return this.storage.db.transaction(async (tx) => {
      const [project] = await tx
        .select({ id: projects.id })
        .from(projects)
        .where(and(eq(projects.id, projectId), eq(projects.tenant, tenant)))
        .for('share');
      if (!project) throw new NotFoundException('Project was not found.');
      const report = await this.invitation(tx, code);
      if (report.id !== reportId) throw new NotFoundException('Source invitation is unavailable.');
      const [prior] = await tx
        .select()
        .from(agencySources)
        .where(and(eq(agencySources.reportId, reportId), eq(agencySources.projectId, projectId)));
      if (prior && !prior.revokedAt && prior.approvedByTenant === tenant) {
        if (prior.label !== label)
          throw new ConflictException('Revoke the current approval before changing its shared label.');
        return { approvalId: prior.approvalId, label, dataset, approvedAt: prior.approvedAt };
      }
      const [{ count }] = await tx
        .select({ count: sql<number>`count(*)::int` })
        .from(agencySources)
        .innerJoin(
          projects,
          and(eq(projects.id, agencySources.projectId), eq(projects.tenant, agencySources.approvedByTenant)),
        )
        .where(and(eq(agencySources.reportId, reportId), isNull(agencySources.revokedAt)));
      if (count >= sourceLimit) throw new ConflictException('This agency report already has 20 approved sources.');
      const grant = {
        approvedByTenant: tenant,
        label,
        dataset,
        approvalId: randomUUID(),
        approvedAt: new Date(),
        revokedAt: null,
      } as const;
      const [source] = await tx
        .insert(agencySources)
        .values({ reportId, projectId, ...grant })
        .onConflictDoUpdate({ target: [agencySources.reportId, agencySources.projectId], set: grant })
        .returning(sourceFields);
      return source;
    });
  }
  async approvals(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    return this.storage.db
      .select({ ...sourceFields, reportId: agencyReports.id, reportTitle: agencyReports.title })
      .from(agencySources)
      .innerJoin(agencyReports, eq(agencyReports.id, agencySources.reportId))
      .where(
        and(
          eq(agencySources.projectId, projectId),
          eq(agencySources.approvedByTenant, tenant),
          isNull(agencySources.revokedAt),
        ),
      )
      .orderBy(agencySources.approvedAt, agencySources.approvalId)
      .limit(page.limit)
      .offset(page.offset);
  }
  async withdraw(tenant: string, projectId: string, approvalId: string) {
    await this.research.project(tenant, projectId);
    const [revoked] = await this.storage.db
      .update(agencySources)
      .set({ revokedAt: new Date() })
      .where(
        and(
          eq(agencySources.projectId, projectId),
          eq(agencySources.approvalId, approvalId),
          eq(agencySources.approvedByTenant, tenant),
        ),
      )
      .returning({ approvalId: agencySources.approvalId });
    if (!revoked) throw new NotFoundException('Project approval was not found.');
    return { revoked: true };
  }
  async sources(tenant: string, projectId: string, reportId: string, page: Page) {
    return this.storage.db.transaction(async (tx) => {
      await this.lockReport(tx, tenant, projectId, reportId);
      return tx
        .select(sourceFields)
        .from(agencySources)
        .innerJoin(
          projects,
          and(eq(projects.id, agencySources.projectId), eq(projects.tenant, agencySources.approvedByTenant)),
        )
        .where(and(eq(agencySources.reportId, reportId), isNull(agencySources.revokedAt)))
        .orderBy(agencySources.approvedAt, agencySources.approvalId)
        .limit(page.limit)
        .offset(page.offset);
    });
  }
  async issueShare(tenant: string, projectId: string, reportId: string, selected: string[], hours: number) {
    return this.storage.db.transaction(async (tx) => {
      await this.lockReport(tx, tenant, projectId, reportId);
      const live = await tx
        .select({ id: agencySources.approvalId })
        .from(agencySources)
        .innerJoin(
          projects,
          and(eq(projects.id, agencySources.projectId), eq(projects.tenant, agencySources.approvedByTenant)),
        )
        .where(
          and(
            eq(agencySources.reportId, reportId),
            isNull(agencySources.revokedAt),
            inArray(agencySources.approvalId, selected),
          ),
        )
        .for('share');
      if (live.length !== selected.length)
        throw new BadRequestException('Each selected source requires an active approval for this report.');
      const token = 'pshr_' + randomBytes(32).toString('base64url'),
        expiresAt = expiresAfter(hours);
      await tx
        .update(agencyReports)
        .set({ shareHash: digest(token), shareExpiresAt: expiresAt, shareSources: selected })
        .where(eq(agencyReports.id, reportId));
      return { token, expiresAt, sources: selected.length };
    });
  }
  ownerSummary(tenant: string, projectId: string, reportId: string, page: Page) {
    return this.summary(reportId, page, sql`owner.id=${projectId} and owner.tenant=${tenant}`, false);
  }
  sharedSummary(reportId: string, authorization: string | undefined, page: Page) {
    const match = /^Bearer (pshr_[A-Za-z0-9_-]{43})$/.exec(authorization ?? '');
    if (!match) throw new NotFoundException('Shared report is unavailable.');
    return this.summary(reportId, page, sql`r.share_hash=${digest(match[1]!)} and r.share_expires_at>now()`, true);
  }
  private async summary(reportId: string, page: Page, access: SQL, frozen: boolean) {
    type Counts = Partial<Record<CitationBucket, number>>;
    const [report] = await this.storage.db.select({
      title: sql<string>`report.title`,
      total: sql<number>`report.total`,
      coverage: sql<Counts>`report.coverage`,
      sources: sql<{ label: string; coverage: Counts }[]>`report.sources`,
    }).from(sql`(with authorized as (
        select r.title,r.id,r.share_sources from agency_reports r join projects owner on owner.id=r.owner_project_id
          and owner.tenant=r.owner_tenant where r.id=${reportId} and ${access}
      ), scoped_projects as (
        select p.id,p.domain,a.label,a.approval_id from agency_sources a join authorized r on r.id=a.report_id
        join projects p on p.id=a.project_id and p.tenant=a.approved_by_tenant where a.revoked_at is null
          and a.dataset=${dataset} and ${frozen ? sql`r.share_sources ? a.approval_id::text` : sql`true`}
      ), ${classifiedAnswers}, per_bucket as (
        select project_id,bucket,count(*)::int as n from classified group by project_id,bucket
      ), by_source as (
        select p.label,p.approval_id, coalesce(jsonb_object_agg(b.bucket,b.n) filter(where b.bucket is not null),'{}'::jsonb) as coverage
        from scoped_projects p left join per_bucket b on b.project_id=p.id group by p.label,p.approval_id
      ) select r.title,(select count(*)::int from scoped_projects) as total,
        (select coalesce(jsonb_object_agg(bucket,n),'{}'::jsonb) from (select bucket,sum(n)::int as n from per_bucket group by bucket) counts) as coverage,
        (select coalesce(jsonb_agg(jsonb_build_object('label',label,'coverage',coverage) order by label collate "C",approval_id),'[]'::jsonb)
          from (select * from by_source order by label collate "C",approval_id limit ${page.limit} offset ${page.offset}) selected) as sources
      from authorized r) report`);
    if (!report) throw new NotFoundException('Agency report is unavailable.');
    const complete = (counts: Counts) => Object.fromEntries(citationBuckets.map((key) => [key, counts[key] ?? 0]));
    return {
      version: 1,
      title: report.title,
      dataset,
      totalSources: report.total,
      ...page,
      coverage: complete(report.coverage),
      sources: report.sources.map((row) => ({ label: row.label, coverage: complete(row.coverage) })),
    };
  }
}
