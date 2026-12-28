import { sql, type SQL } from 'drizzle-orm';

// Keep literal selector spellings for matching. An unreported model or automatic
// routing label does not identify the model which supplied the observation.
function selector(field: string) {
  return sql`case when jsonb_typeof(details -> ${field}::text) = 'string'
    and lower(trim(details ->> ${field}::text)) not in
      ('', 'unknown', 'unspecified', 'unavailable', 'not supplied', 'not reported', 'n/a', 'auto', 'default')
    then details ->> ${field}::text end`;
}

function localeSelector(field: 'market' | 'language') {
  // These collectors formerly copied project defaults into captures without sending either setting.
  return sql`case when provider_id in ('dataforseo','exa-answer','you-research','grok-search')
    and details->>'method' = 'model-api' and not (details ? ${field + 'Source'}::text)
    then null else ${selector(field)} end`;
}

// A single historical SerpApi capture can carry its final answer receipt in a run-level ledger.
export function answerReceipt(provider: SQL, details: SQL, observations: SQL, anchorCount: SQL) {
  return sql`case when jsonb_typeof(${details}->'supplierSearchId')='string'
      then nullif(trim(${details}->>'supplierSearchId'),'')
    when ${provider}='serpapi' and ${anchorCount}=1 then (
      select max(nullif(trim(entry->'details'->'receipts'->-1->>'searchId'),''))
      from jsonb_array_elements(${observations}) entry where entry->>'kind'='collection-receipt'
      having count(*)=1 and bool_and(jsonb_typeof(entry->'details'->'receipts'->-1->'searchId')='string')
    ) end`;
}

export function answerMeasurements(projectId: string, window: SQL, withSources = false) {
  return sql`answer_runs as (
      select r.id, r.provider_id, r.series, r.input, r.observations, r.created_at
      from research_runs r where r.project_id = ${projectId} and r.status = 'completed'
        and (r.observations @> '[{"kind":"answer"}]'::jsonb or
             r.observations @> '[{"kind":"answer-availability","details":{"status":"no answer returned"}}]'::jsonb)
    ), anchors as (
      select r.*, a.ordinal, a.o -> 'details' as details, a.o ->> 'label' as label,
        a.o ->> 'kind' = 'answer' as returned, count(*) over (partition by r.id) as anchor_count
      from answer_runs r cross join lateral jsonb_array_elements(r.observations) with ordinality a(o, ordinal)
      where (a.o ->> 'kind' = 'answer' and jsonb_typeof(a.o -> 'value')='string' and trim(a.o ->> 'value') <> '')
        or (a.o ->> 'kind' = 'answer-availability'
        and a.o -> 'details' ->> 'status' = 'no answer returned')
    ), identities as (
      select id, created_at, ordinal, returned, details, jsonb_build_object('series', series, 'providerId', provider_id,
        'prompt', case when jsonb_typeof(details->'prompt') = 'string' and trim(details->>'prompt') <> ''
          then details->>'prompt' when trim(label) <> '' and label in (input->>'query', input->>'prompt') then label end,
        'engine', ${selector('engine')}, 'method', ${selector('method')},
        'model', case
          -- These older collectors copied a request setting into model when the supplier omitted it.
          when provider_id in ('dataforseo', 'grok-search', 'brave-answers')
            and details->>'method' = 'model-api' and (details->>'modelSource') is distinct from 'provider'
            then case when provider_id = 'dataforseo' and jsonb_typeof(input->'model') = 'string'
              and details->>'model' <> input->>'model' then ${selector('model')} end
          else ${selector('model')} end,
        'market', ${localeSelector('market')}, 'language', ${localeSelector('language')}) as selectors,
        case when details ->> 'method' = 'import' then 'import:' || encode(sha256(convert_to(input::text,'UTF8')),'hex')
          else coalesce('receipt:' || ${answerReceipt(sql`a.provider_id`, sql`a.details`, sql`a.observations`, sql`a.anchor_count`)}, 'run:' || id::text) end as sample_key,
        case when (details ->> 'observedAt' ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}T.*(Z|[+-][0-9]{2}:[0-9]{2})$'
          or (provider_id = 'dataforseo' and details ->> 'observedAt' ~
            '^[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}([.][0-9]+)? [+-][0-9]{2}:[0-9]{2}$'))
          and pg_input_is_valid(details ->> 'observedAt','timestamp with time zone')
          then (details ->> 'observedAt')::timestamptz end as captured
      from anchors a
    ), occurrences as (
      select i.*, row_number() over(partition by id,selectors order by ordinal) as occurrence,
        count(*) filter(where returned) over(partition by id,selectors,details->>'observedAt') as possible_answers
      from identities i
    ), first_capture as (
      -- Deduplicate before window selection. Re-importing old undated evidence cannot move it into a later period.
      select distinct on (selectors, sample_key, occurrence) * from occurrences
      order by selectors, sample_key, occurrence, created_at, id
    ), dated as (
      select fc.*, coalesce(captured, created_at) as measured_at from first_capture fc
    ), samples as (
      select d.*, m.mentioned, m.cited, m.source_hosts
      from dated d join research_runs stored on stored.id=d.id left join lateral (
        select bool_or(o->'value'='1'::jsonb) filter (where o->>'kind'='mention' and o->'value' in ('0'::jsonb,'1'::jsonb)) as mentioned,
          bool_or(o->'value' > '0'::jsonb) filter (where o->>'kind'='cited-pages' and jsonb_typeof(o->'value')='number'
            and (o->'value' > '0'::jsonb or (o->'value'='0'::jsonb and coalesce(o->'details'->>'coverage','supplied')='supplied'))) as cited,
          ${withSources ? sql`array_agg(substring(lower(o->>'url') from '^https?://([^/?#]+)')) filter
            (where o->>'kind'='citation' and (o->>'url') ~* '^https?://[^/?#]+')` : sql`null::text[]`} as source_hosts
        -- Without a unique answer in this observed context, a metric cannot be attributed to it.
        from jsonb_array_elements(stored.observations) o where d.returned and d.possible_answers = 1
          and o->>'kind' in ('mention','cited-pages','citation')
          and not exists (select 1 from unnest(array['prompt','engine','method','model','market','language','observedAt']) field
            where (o->'details'->field) is distinct from (d.details->field))
      ) m on true
      where ${window}
    )`;
}
