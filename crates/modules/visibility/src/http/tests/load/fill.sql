-- SPDX-License-Identifier: Apache-2.0
-- 200 prompts on 5 engines, asked three times a day up to 'LAST', with what the judge says of 6 companies and two links an
-- answer. The day tables are then counted from these answers. FIRST and LAST are dates.
DELETE FROM visibility_day_pairs;
DELETE FROM visibility_day_reads;
DELETE FROM visibility_day_companies;
DELETE FROM visibility_day_domains;
DELETE FROM visibility_day_searches;
DELETE FROM visibility_answers;
INSERT INTO visibility_prompts
  SELECT (jsonb_populate_record(NULL::visibility_prompts, to_jsonb(one) || jsonb_build_object(
    'id', gen_random_uuid(), 'text', 'Which salon tool is best for case ' || n || '?', 'text_key', 'which salon tool ' || n))).*
  FROM (SELECT * FROM visibility_prompts LIMIT 1) one, generate_series(1, 199) n;
INSERT INTO visibility_prompt_tags (id, workspace_id, project_id, prompt_id, tag, created_at, updated_at)
  SELECT gen_random_uuid(), workspace_id, project_id, id, 'topic ' || abs(hashtext(id::text)) % 12, now(), now()
  FROM visibility_prompts
  ON CONFLICT DO NOTHING;
INSERT INTO visibility_engines
  SELECT (jsonb_populate_record(NULL::visibility_engines, to_jsonb(one) || jsonb_build_object('id', gen_random_uuid(), 'engine_key', 'engine-' || n))).*
  FROM (SELECT * FROM visibility_engines LIMIT 1) one, generate_series(1, 4) n;
INSERT INTO visibility_answers (id, workspace_id, project_id, prompt_id, engine_id, plugin_id, country, language, asked_at,
    received_at, text, format, refused, searches_state, source, source_ref, derived_version, created_at, updated_at)
  SELECT gen_random_uuid(), p.workspace_id, p.project_id, p.id, e.id, e.plugin_id, 'US', 'en', asked.at,
    asked.at + interval '20 seconds',
    'For case ' || abs(hashtext(p.id::text || asked.at)) || ' several tools are named often. Acme Booking is praised for its text '
      || (ARRAY['reminders', 'prices', 'calendar', 'support'])[1 + abs(hashtext(e.id::text || asked.at)) % 4] || '.',
    'plain', false, 'shown', 'imported', p.id || ' ' || e.id || ' ' || asked.at, 0, asked.at, asked.at
  FROM visibility_prompts p, visibility_engines e, generate_series(DATE 'FIRST', DATE 'LAST', '1 day') d,
    generate_series(0, 2) n, LATERAL (SELECT (d + make_interval(hours => 1 + 3 * n))::timestamp AT TIME ZONE 'UTC' AS at) asked;
INSERT INTO visibility_verdicts (id, workspace_id, project_id, answer_id, company_id, state, recommended, tone,
    mention_confidence, tone_confidence, passage_start, passage_end, first_offset, mention_count, position, judge_version,
    created_at, updated_at)
  SELECT gen_random_uuid(), a.workspace_id, a.project_id, a.id, c.id, 'named', h % 4 = 0,
    (ARRAY['positive', 'positive', 'neutral', 'neutral', 'mixed', 'negative'])[1 + h % 6], 0.9, 0.5 + (h % 50) / 100.0,
    position('Acme Booking' in a.text) - 1, char_length(a.text) - 1, position('Acme Booking' in a.text) - 1, 1, 1 + h % 5,
    'load', a.created_at, a.created_at
  FROM visibility_answers a, visibility_companies c, LATERAL (SELECT abs(hashtext(a.id::text || c.id)) AS h) dice
  WHERE h % 2 = 0;
INSERT INTO visibility_citations (id, workspace_id, project_id, answer_id, position, url_as_returned, url, page_key, domain,
    created_at, updated_at)
  SELECT gen_random_uuid(), a.workspace_id, a.project_id, a.id, n, 'https://' || page, 'https://' || page, page, site,
    a.created_at, a.created_at
  FROM visibility_answers a, generate_series(0, 1) n, LATERAL (SELECT abs(hashtext(a.id::text || n)) AS h) dice,
    LATERAL (SELECT 'site-' || h % 400 || '.example.com' AS site) named, LATERAL (SELECT site || '/page-' || h % 25 AS page) cited;
INSERT INTO visibility_answer_searches (id, workspace_id, project_id, answer_id, position, query, query_key, created_at,
    updated_at)
  SELECT gen_random_uuid(), a.workspace_id, a.project_id, a.id, 0, query, query, a.created_at, a.created_at
  FROM visibility_answers a, LATERAL (SELECT 'salon tool ' || abs(hashtext(a.id::text)) % 900 AS query) searched;
INSERT INTO visibility_day_pairs (id, workspace_id, project_id, day, prompt_id, engine_id, country, planned, answered, read,
    refused, empty, not_checked, created_at, updated_at)
  SELECT gen_random_uuid(), workspace_id, project_id, (asked_at AT TIME ZONE 'UTC')::date AS day, prompt_id, engine_id, country,
    count(*), count(*), count(*), 0, 0, 0, now(), now()
  FROM visibility_answers GROUP BY workspace_id, project_id, day, prompt_id, engine_id, country;
INSERT INTO visibility_day_reads (id, workspace_id, project_id, day, prompt_id, engine_id, country, answers, companies,
    created_at, updated_at)
  SELECT gen_random_uuid(), workspace_id, project_id, day, prompt_id, engine_id, country, answered,
    (SELECT array_agg(id ORDER BY id) FROM visibility_companies), now(), now()
  FROM visibility_day_pairs;
INSERT INTO visibility_day_companies (id, workspace_id, project_id, day, prompt_id, engine_id, country, company_id, named,
    recommended, knows_nothing, position_sum, placed, position_squares, first_places, positive, neutral, mixed, negative,
    created_at, updated_at)
  SELECT gen_random_uuid(), a.workspace_id, a.project_id, (a.asked_at AT TIME ZONE 'UTC')::date AS day, a.prompt_id, a.engine_id,
    a.country, v.company_id, count(*), count(*) FILTER (WHERE v.recommended), 0, sum(v.position), count(*),
    sum(v.position * v.position), count(*) FILTER (WHERE v.position = 1), count(*) FILTER (WHERE v.tone = 'positive'),
    count(*) FILTER (WHERE v.tone = 'neutral'), count(*) FILTER (WHERE v.tone = 'mixed'),
    count(*) FILTER (WHERE v.tone = 'negative'), now(), now()
  FROM visibility_answers a JOIN visibility_verdicts v ON v.answer_id = a.id
  GROUP BY a.workspace_id, a.project_id, day, a.prompt_id, a.engine_id, a.country, v.company_id;
INSERT INTO visibility_day_domains (id, workspace_id, project_id, day, prompt_id, engine_id, country, domain, citations, answers,
    answers_naming_brand, place_sum, created_at, updated_at)
  SELECT gen_random_uuid(), a.workspace_id, a.project_id, (a.asked_at AT TIME ZONE 'UTC')::date AS day, a.prompt_id, a.engine_id,
    a.country, c.domain, count(*), count(DISTINCT a.id), 0, sum(c.position + 1), now(), now()
  FROM visibility_answers a JOIN visibility_citations c ON c.answer_id = a.id
  GROUP BY a.workspace_id, a.project_id, day, a.prompt_id, a.engine_id, a.country, c.domain;
INSERT INTO visibility_day_searches (id, workspace_id, project_id, day, prompt_id, engine_id, country, query_key, answers,
    answers_read, answers_naming_brand, created_at, updated_at)
  SELECT gen_random_uuid(), a.workspace_id, a.project_id, (a.asked_at AT TIME ZONE 'UTC')::date AS day, a.prompt_id, a.engine_id,
    a.country, s.query_key, count(DISTINCT a.id), count(DISTINCT a.id), 0, now(), now()
  FROM visibility_answers a JOIN visibility_answer_searches s ON s.answer_id = a.id
  GROUP BY a.workspace_id, a.project_id, day, a.prompt_id, a.engine_id, a.country, s.query_key;
ANALYZE;
