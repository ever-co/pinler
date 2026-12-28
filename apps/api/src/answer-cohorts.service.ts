import { BadRequestException, Inject, Injectable } from '@nestjs/common';
import { sql } from 'drizzle-orm';
import { answerMeasurements } from './answer-measurements.js';
import { ResearchDatabase } from './database.js';
import { type Page, ResearchService } from './research.service.js';

const day = 86_400_000;

export function dateWindow(from: unknown, to: unknown) {
  function dayStart(value: unknown) {
    if (typeof value === 'string' && /^\d{4}-\d\d-\d\d$/.test(value) && !value.startsWith('0000-')) {
      const instant = Date.parse(value + 'T00:00:00Z');
      if (Number.isFinite(instant) && new Date(instant).toISOString().slice(0, 10) === value) return instant;
    }
    throw new BadRequestException('Use a valid UTC calendar date in YYYY-MM-DD format.');
  }
  const start = dayStart(from), last = dayStart(to);
  if (last < start || last - start >= 365 * day) {
    throw new BadRequestException('Each window must cover between 1 and 365 UTC calendar days.');
  }
  return { from: from as string, to: to as string, start, end: last + day };
}

type Window = ReturnType<typeof dateWindow>;
type Metric = { positive: number; known: number; unknown: number };
type Evidence = { runId: string; observedAt: string; dateSource: 'captured' | 'run'; state: 'returned' | 'no-answer' };
type Stats = {
  samples: number; returned: number; noAnswer: number; mention: Metric; citation: Metric;
  firstSampleAt: string | null; lastSampleAt: string | null; evidence: Evidence[];
};
type Selectors = {
  providerId: string; series: string; prompt: string | null; engine: string | null; method: string | null;
  model: string | null; market: string | null; language: string | null;
};
type Periods = { baseline?: Stats; current?: Stats };
type ReportRow = { selectors: Selectors; periods: Periods };

function emptyStats(): Stats {
  return { samples: 0, returned: 0, noAnswer: 0, mention: { positive: 0, known: 0, unknown: 0 },
    citation: { positive: 0, known: 0, unknown: 0 }, firstSampleAt: null, lastSampleAt: null, evidence: [] };
}

function delta(before: Metric, after: Metric) {
  if (!before.known || !after.known) return null;
  return Math.round((after.positive / after.known - before.positive / before.known) * 10000) / 100;
}

function group({ selectors, periods }: ReportRow) {
  const baseline = periods.baseline ?? emptyStats(), current = periods.current ?? emptyStats();
  const status = Object.values(selectors).includes(null) ? 'unknown-context' :
    !periods.baseline ? 'current-only' : !periods.current ? 'baseline-only' : 'comparable';
  return { ...selectors, baseline, current, comparison: {
    status, mentionDeltaPp: status === 'comparable' ? delta(baseline.mention, current.mention) : null,
    citationDeltaPp: status === 'comparable' ? delta(baseline.citation, current.citation) : null,
  } };
}

@Injectable()
export class AnswerCohortsService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService) {}

  async read(tenant: string, projectId: string, baseline: Window, current: Window, page: Page, evidence: Page) {
    await this.research.project(tenant, projectId);
    if (baseline.end > current.start) throw new BadRequestException('The baseline window must end before the current window starts.');
    if (evidence.limit > 20) throw new BadRequestException('Select at most 20 evidence samples per page.');
    const stamp = (time: number) => sql`to_timestamp(${time / 1000})`;
    const selected = await this.storage.db.select({
      totals: sql<Periods | null>`report.totals`,
      totalGroups: sql<number>`report.total_groups`, comparableGroups: sql<number>`report.comparable_groups`,
      groups: sql<ReportRow[]>`report.groups`,
    }).from(sql`(with ${answerMeasurements(projectId, sql`(measured_at >= ${stamp(baseline.start)} and measured_at < ${stamp(baseline.end)})
        or (measured_at >= ${stamp(current.start)} and measured_at < ${stamp(current.end)})`)}, periods as (
      select samples.*, case when measured_at < ${stamp(baseline.end)} then 'baseline' else 'current' end as period from samples
    ), ranked as (
      select selectors, period, measured_at, returned, mentioned, cited, id, ordinal,
        jsonb_build_object('runId',id,'observedAt',to_char(measured_at at time zone 'UTC','YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
          'dateSource',case when captured is null then 'run' else 'captured' end,
          'state',case when returned then 'returned' else 'no-answer' end) as evidence,
        row_number() over(partition by selectors,period order by measured_at desc,id desc,ordinal) as group_rank,
        row_number() over(partition by period order by measured_at desc,id desc,ordinal) as period_rank
      from periods
    ), scopes as (
      select s.*, scope.selectors as scope_key, scope.evidence_rank from ranked s
        cross join lateral (values (s.selectors,s.group_rank),(null::jsonb,s.period_rank)) scope(selectors,evidence_rank)
    ), counts as (
      select scope_key as selectors, period, jsonb_build_object('samples',count(*),
        'returned',count(*) filter(where returned),'noAnswer',count(*) filter(where not returned),
        'mention',jsonb_build_object('positive',count(*) filter(where mentioned),'known',count(mentioned),
          'unknown',count(*) filter(where returned and mentioned is null)),
        'citation',jsonb_build_object('positive',count(*) filter(where cited),'known',count(cited),
          'unknown',count(*) filter(where returned and cited is null)),
        'firstSampleAt',to_char(min(measured_at) at time zone 'UTC','YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        'lastSampleAt',to_char(max(measured_at) at time zone 'UTC','YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        'evidence',coalesce(jsonb_agg(evidence order by evidence_rank) filter(where evidence_rank > ${evidence.offset}
          and evidence_rank <= ${evidence.offset + evidence.limit}), '[]'::jsonb)) as stats
      from scopes group by scope_key,period
    ), paired as (
      select selectors,jsonb_object_agg(period,stats) as periods from counts group by selectors
    ) select (select periods from paired where selectors is null) as totals,
        (select count(*)::int from paired where selectors is not null) as total_groups,
        (select count(*)::int from paired where selectors = jsonb_strip_nulls(selectors)
          and periods ? 'baseline' and periods ? 'current') as comparable_groups,
        coalesce((select jsonb_agg(jsonb_build_object('selectors', selectors, 'periods', periods) order by selectors)
          from (select selectors, periods from paired where selectors is not null order by selectors
            limit ${page.limit} offset ${page.offset}) p), '[]'::jsonb) as groups) report`);
    const row = selected[0];
    return { projectId, baseline: { from: baseline.from, to: baseline.to, ...(row.totals?.baseline ?? emptyStats()) },
      current: { from: current.from, to: current.to, ...(row.totals?.current ?? emptyStats()) },
      totalGroups: row.totalGroups, comparableGroups: row.comparableGroups, ...page, evidenceLimit: evidence.limit,
      evidenceOffset: evidence.offset, groups: row.groups.map(group) };
  }
}
