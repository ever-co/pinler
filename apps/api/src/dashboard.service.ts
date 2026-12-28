import { BadRequestException, Inject, Injectable } from '@nestjs/common';
import { sql } from 'drizzle-orm';
import { answerMeasurements } from './answer-measurements.js';
import { readOrganicRanks } from './organic-ranks.js';
import { readSiteAuthority } from './site-authority.js';
import { ResearchDatabase } from './database.js';
import { ResearchService } from './research.service.js';
import { actionStates, actions, runs } from './schema.js';

interface AnswerCoverage {
  providerId: string; engine: string | null; method: string | null; samples: number; noAnswer: number;
  mentionKnown: number; mentioned: number; citationKnown: number; cited: number;
}

@Injectable()
export class DashboardService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService) {}

  async read(tenant: string, projectId: string, range?: string) {
    const project = await this.research.project(tenant, projectId);
    const days = range === undefined ? 30 : Number(range);
    if (!Number.isInteger(days) || days < 1 || days > 365 || (range !== undefined && !/^\d+$/.test(range))) {
      throw new BadRequestException('Select a window between 1 and 365 days.');
    }
    const since = new Date(Date.now() - days * 86400000).toISOString();
    // Reduce observations inside PostgreSQL; the API never loads the raw answer text to render the overview.
    const db = this.storage.db;
    const statusCounts = await db.select({ status: runs.status, count: sql<number>`count(*)::int` }).from(runs)
      .where(sql`${runs.projectId} = ${projectId} and ${runs.createdAt} >= ${since}::timestamptz`).groupBy(runs.status);
    const actionCounts = await db.select({ status: actions.status, count: sql<number>`count(*)::int` }).from(actions)
      .where(sql`${actions.projectId} = ${projectId}`).groupBy(actions.status);
    const organicRanks = await readOrganicRanks(db, projectId, since);
    const authority = await readSiteAuthority(db, projectId, project.domain);

    const [answerReport] = await db.select({
      answerCoverage: sql<AnswerCoverage[]>`report.coverage`,
      citationSources: sql<{ host: string; citations: number }[]>`report.sources`,
    }).from(sql`(with ${answerMeasurements(projectId, sql`measured_at >= ${since}::timestamptz and measured_at <= current_timestamp`, true)},
      coverage as (
        select selectors->>'providerId' as "providerId", selectors->>'engine' as engine, selectors->>'method' as method,
          count(*) filter(where returned)::int as samples, count(*) filter(where not returned)::int as "noAnswer",
          count(mentioned)::int as "mentionKnown", count(*) filter(where mentioned)::int as mentioned,
          count(cited)::int as "citationKnown", count(*) filter(where cited)::int as cited
        from samples group by 1,2,3
      ), sources as (
        select host,count(*)::int as citations from samples cross join lateral unnest(source_hosts) as source(host)
        group by host order by citations desc,host limit 50
      ) select coalesce((select jsonb_agg(coverage order by "providerId",engine,method) from coverage),'[]'::jsonb) as coverage,
        coalesce((select jsonb_agg(sources order by citations desc,host) from sources),'[]'::jsonb) as sources) report`);
    const { answerCoverage, citationSources } = answerReport;
    const runCounts = { queued: 0, running: 0, completed: 0, failed: 0 };
    for (const row of statusCounts) runCounts[row.status] = row.count;
    const recommendationCounts = Object.fromEntries(actionStates.map(status => [status, 0]));
    for (const row of actionCounts) recommendationCounts[row.status] = row.count;
    return { days, since, runCounts, organicRanks, answerCoverage, citationSources, recommendationCounts, authority };
  }
}
