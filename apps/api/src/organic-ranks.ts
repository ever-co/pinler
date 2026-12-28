import { sql } from 'drizzle-orm';
import type { RankEvidence } from '@ever-pinler/plugin-sdk';
import type { ResearchDatabase } from './database.js';

type RawEvidence = Omit<RankEvidence, 'status' | 'returned'> & { state: string | null; returned: unknown; position: number | null };

export async function readOrganicRanks(db: ResearchDatabase['db'], projectId: string, since: string) {
  const rows = await db.select({
    providerId: sql<string>`provider_id`, series: sql<string>`series`, keyword: sql<string>`keyword`,
    samples: sql<number>`count(*)::int`, rankedSamples: sql<number>`count(position)::int`,
    bestPosition: sql<number | null>`min(position)`,
    evidence: sql<RawEvidence>`(array_agg(jsonb_build_object('runId', id, 'index', ordinal-1, 'state', state,
      'returned', returned, 'position', position, 'dateSource', case when captured is null then 'run' else 'supplier' end,
      'observedAt', to_char(measured_at at time zone 'UTC','YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))
      order by measured_at desc, created_at desc, id desc, ordinal))[1]`,
  }).from(sql`(with readings as (
    select r.id, r.created_at, r.provider_id, r.series, ordinal, o->>'label' as keyword,
      row_number() over (partition by r.id, o->>'label' order by ordinal) as occurrence,
      case when jsonb_typeof(o->'details'->'supplierSearchId')='string' and trim(o->'details'->>'supplierSearchId') <> ''
        then 'search:' || (o->'details'->>'supplierSearchId')
        when r.provider_id='dataforseo' and jsonb_typeof(o->'details'->'taskId')='string' and trim(o->'details'->>'taskId') <> ''
        then 'task:' || (o->'details'->>'taskId') else 'run:' || r.id::text end as receipt,
      coalesce(o->'details'->>'observedAt', case when r.provider_id='dataforseo' then o->'details'->>'datetime' end) as stamp,
      o->'details'->>'state' as state, o->'details'->'returned' as returned,
      case when jsonb_typeof(o->'value') = 'number' then case
        when (o->>'value')::numeric between 1 and 2147483647 and trunc((o->>'value')::numeric) = (o->>'value')::numeric
        then (o->>'value')::numeric::integer end end as position
    from research_runs r cross join lateral jsonb_array_elements(r.observations) with ordinality as obs(o, ordinal)
    where r.project_id=${projectId} and r.status='completed' and r.observations @> '[{"kind":"rank"}]'::jsonb and o->>'kind'='rank'
  ), first_receipts as (
    select distinct on (provider_id, series, keyword, receipt, occurrence) *,
      case when (stamp ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}T.*(Z|[+-][0-9]{2}:[0-9]{2})$'
        or (provider_id='dataforseo' and stamp ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}([.][0-9]+)? [+-][0-9]{2}:[0-9]{2}$'))
        and pg_input_is_valid(stamp,'timestamp with time zone') then stamp::timestamptz end as captured
    from readings order by provider_id, series, keyword, receipt, occurrence, created_at, id
  ) select *, coalesce(captured,created_at) as measured_at from first_receipts) as samples`)
    .where(sql`measured_at >= ${since}::timestamptz and measured_at <= current_timestamp`)
    .groupBy(sql`provider_id, series, keyword`).orderBy(sql`max(measured_at) desc, series, keyword`).limit(100);

  return rows.map(({ evidence, ...summary }) => {
    const { runId, index, state, position, observedAt, dateSource } = evidence;
    const returned = typeof evidence.returned === 'number' && Number.isSafeInteger(evidence.returned) &&
      evidence.returned >= 0 ? evidence.returned : null;
    let status: RankEvidence['status'] = 'unknown';
    if (position !== null) status = 'ranked';
    else if (state === 'found') status = 'found-without-position';
    else if (state === 'not in returned results' && returned !== null && returned > 0) status = 'outside-observed';
    else if (state === 'empty result list' && returned === 0) status = 'empty-results';
    else if (state === 'partial result list') status = 'partial-results';
    return { ...summary, latestPosition: position, latestEvidence: { runId, index, returned, status, observedAt, dateSource } };
  });
}
