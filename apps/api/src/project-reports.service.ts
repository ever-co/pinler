import { BadRequestException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { citationBuckets, type CitationBucket, type ProjectReport, type ReportGroup } from '@ever-pinler/plugin-sdk';
import { sql } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import { ResearchService, type Page } from './research.service.js';
import { loadReports } from './report-definitions.js';
import { classifiedAnswers } from './citation-dataset.js';

@Injectable()
export class ProjectReports {
  private readonly definitions = loadReports();

  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService) {}

  async list(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    const all = [...this.definitions.values()].sort((a, b) => a.id.localeCompare(b.id));
    return { reports: all.slice(page.offset, page.offset + page.limit), total: all.length, ...page };
  }

  async read(tenant: string, projectId: string, reportId: string, page: Page, evidence: Page, groupKey?: string): Promise<ProjectReport> {
    await this.research.project(tenant, projectId);
    const definition = this.definitions.get(reportId);
    if (!definition) throw new NotFoundException('Report was not found.');
    if (groupKey !== undefined && !/^[a-f0-9]{64}$/.test(groupKey)) throw new BadRequestException('Invalid evidence group.');
    if (evidence.limit > 20) throw new BadRequestException('Select at most 20 evidence records per group.');
    const included = sql.join(definition.include.map(bucket => sql`${bucket}`), sql`, `);
    const engineGroup = definition.groupBy === 'question-engine' ? sql`engine` : sql`null::text`;
    // Reduce a project's observations inside PostgreSQL. Definitions can select a population and grouping,
    // but have no code, credentials, SQL, database connection or access to the unprojected rows.
    const [report] = await this.storage.db.select({
      coverage: sql<Partial<Record<CitationBucket, number>>>`report.coverage`,
      totalGroups: sql<number>`report.total_groups`, groups: sql<ReportGroup[]>`report.groups`,
    }).from(sql`(with scoped_projects as (select id, domain from projects where id=${projectId} and tenant=${tenant}), ${classifiedAnswers}, eligible as (
      select *, ${engineGroup} as group_engine from classified where bucket in (${included})
    ), populations as (
      select question,group_engine,count(*)::int as samples,
        encode(sha256(convert_to(jsonb_build_array(question,group_engine)::text,'UTF8')),'hex') as key
      from eligible group by question,group_engine
    ), page_groups as (
      select * from populations where ${groupKey === undefined ? sql`true` : sql`key=${groupKey}`}
      order by samples desc,question collate "C",group_engine collate "C" nulls first limit ${page.limit} offset ${page.offset}
    ), page_rows as (
      select g.*, coalesce(e.records,'[]'::jsonb) as evidence from page_groups g
        cross join lateral (select jsonb_agg(jsonb_build_object('runId',id,'answerIndex',answer_index,'providerId',provider_id,
          'engine',engine,'recordedAt',created_at,'bucket',bucket,
          'coverageIndex',case when anchors_in_run=1 and not mixed_context and metric_count=1 then coverage_index end,
          'citationIndex',case when bucket='competing-no-owned' then competing_index end,
          'citationHost',case when bucket='competing-no-owned' then competing_host end)
          order by created_at desc,id,answer_index) as records from (
            select * from eligible where question=g.question and group_engine is not distinct from g.group_engine
            order by created_at desc,id,answer_index limit ${evidence.limit} offset ${evidence.offset}
          ) selected) e
    ) select (select coalesce(jsonb_object_agg(bucket,n),'{}'::jsonb) from (
        select bucket,count(*)::int as n from classified group by bucket) counts) as coverage,
      (select count(*)::int from populations where ${groupKey === undefined ? sql`true` : sql`key=${groupKey}`}) as total_groups,
      (select coalesce(jsonb_agg(jsonb_build_object('key',key,'question',question,'engine',group_engine,
        'samples',samples,'evidence',evidence) order by samples desc,question collate "C",group_engine collate "C" nulls first),'[]'::jsonb)
        from page_rows) as groups) report`);
    const coverage = Object.fromEntries(citationBuckets.map(bucket => [bucket, report.coverage[bucket] ?? 0])) as Record<CitationBucket, number>;
    return { projectId, definition, ...page, evidenceLimit: evidence.limit, evidenceOffset: evidence.offset, coverage,
      totalGroups: report.totalGroups, groups: report.groups };
  }
}
