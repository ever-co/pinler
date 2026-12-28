import { sql } from 'drizzle-orm';
import { answerReceipt } from './answer-measurements.js';

// The caller supplies a scoped_projects relation with already authorized project IDs and domains.
export const classifiedAnswers = sql`raw_anchors as (
      select r.id, r.project_id, p.domain, r.provider_id, r.series, r.input, r.observations, r.created_at,
        o.ordinal - 1 as answer_index, o.item->'details' as d,
        o.item->>'kind' = 'answer' as returned,
        case when jsonb_typeof(o.item->'details'->'prompt')='string' and trim(o.item->'details'->>'prompt') <> ''
          then o.item->'details'->>'prompt'
          when trim(o.item->>'label') <> '' and o.item->>'label' in (r.input->>'query', r.input->>'prompt')
          then o.item->>'label' end as question,
        nullif(trim(o.item->'details'->>'engine'),'') as engine,
        count(*) over(partition by r.id) as anchors_in_run
      from research_runs r inner join scoped_projects p on p.id=r.project_id
        cross join lateral jsonb_array_elements(r.observations) with ordinality o(item,ordinal)
      where r.status='completed' and (
        (o.item->>'kind'='answer' and jsonb_typeof(o.item->'value')='string' and trim(o.item->>'value') <> '')
        or (o.item->>'kind'='answer-availability' and o.item->'details'->>'status'='no answer returned'))
    ), anchors as (
      select id, project_id, domain, provider_id, series, created_at, answer_index, d, returned, question, engine, anchors_in_run,
        case when d->>'method'='import' then 'import:' || encode(sha256(convert_to(input::text,'UTF8')),'hex')
        else coalesce('receipt:' || ${answerReceipt(sql`a.provider_id`, sql`a.d`, sql`a.observations`, sql`a.anchors_in_run`)},
          'run:' || id::text) end as identity,
        row_number() over(partition by id,question,engine order by answer_index) as occurrence
      from raw_anchors a
    ), unique_samples as (
      select distinct on (project_id,provider_id,series,identity,question,engine,occurrence) * from anchors where question is not null
      order by project_id,provider_id,series,identity,question,engine,occurrence,created_at,id
    ), readings as (
      select s.*, facts.* from unique_samples s join research_runs r on r.id=s.id
        cross join lateral (
          select count(*) filter(where kind='cited-pages') as metric_count,
            min(ordinal-1) filter(where kind='cited-pages') as coverage_index,
            min(o->'details'->>'coverage') filter(where kind='cited-pages') as coverage,
            bool_or(o->'value'='0'::jsonb) filter(where kind='cited-pages') as zero_owned,
            bool_or(jsonb_typeof(o->'value')='number' and o->'value' > '0'::jsonb) filter(where kind='cited-pages') as positive_owned,
            bool_or(different_context) as mixed_context,
            count(*) filter(where kind='citation') as sources,
            bool_or(host is null) filter(where kind='citation') as invalid_host,
            bool_or(host=s.domain or right(host,length(s.domain::text)+1)='.'||s.domain or o->'details'->>'owned'='true'
              or o->'details'->>'relationship'='project') filter(where kind='citation') as owned,
            (array_agg(ordinal-1 order by ordinal) filter(where competing))[1] as competing_index,
            (array_agg(host order by ordinal) filter(where competing))[1] as competing_host
          from (
            select facts.*, kind='citation' and o->'details'->>'relationship'='competing'
              and o->'details'->>'owned'='false' and peer <> '' and (host=peer or right(host,length(peer)+1)='.'||peer) as competing
            from (
              select o, ordinal, o->>'kind' as kind,
                trim(trailing '.' from substring(lower(o->>'url') from '^https?://([a-z0-9.-]+)(?::[0-9]+)?(?:[/#?]|$)')) as host,
                lower(o->'details'->>'matchedDomain') as peer,
                exists(select 1 from unnest(array['prompt','engine','model','method','market','language','observedAt']) k
                  where (o->'details'->k) is distinct from (s.d->k)) as different_context
              from jsonb_array_elements(r.observations) with ordinality src(o,ordinal)
              where o->>'kind' in ('citation','cited-pages')
            ) facts
          ) classified
        ) facts
    ), classified as (
      select *, case when not returned then 'no-answer'
        when anchors_in_run <> 1 or metric_count > 1 or mixed_context then 'unattributed'
        when coverage='partial' then 'partial-list'
        when coverage is distinct from 'supplied' then 'missing-list'
        when invalid_host or (zero_owned and owned) then 'unattributed'
        when positive_owned and owned then 'owned-cited'
        when zero_owned and sources=0 then 'empty-list'
        when zero_owned and competing_index is not null then 'competing-no-owned'
        when zero_owned then 'other-sources' else 'unattributed' end as bucket
      from readings
    )`;
