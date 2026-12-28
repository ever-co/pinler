// SPDX-License-Identifier: Apache-2.0
// Runs scenarios of made-up runs through the old figure code: the steps of its queries (answers, first capture, the
// bucket of a question) and its read functions (ranks, authority, site readings, cited sites, cited pages, the overview,
// the answer comparison). A scenario is a list of steps: rows to insert, a moment for the clock, or a read.
import { createHash } from 'node:crypto';
import { insertAction, insertProject, insertRun } from './database.mjs';
import { answerOf } from './cases.mjs';

const built = (name) => 'apps/api/dist/' + name + '.js';

// A fixed id per scenario and label, so every run writes the same rows.
export function idFor(scope, label) {
  const hex = createHash('sha256').update(scope + '\u0000' + label).digest('hex');
  const variant = ((parseInt(hex[16], 16) & 3) | 8).toString(16);
  return [hex.slice(0, 8), hex.slice(8, 12), '4' + hex.slice(13, 16), variant + hex.slice(17, 20), hex.slice(20, 32)].join('-');
}

// A year before 1 keeps its era, which the pattern alone would drop.
const microseconds = (column) => `to_char(${column} at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"')
  || case when extract(year from ${column} at time zone 'UTC') < 0 then ' BC' else '' end`;

// The old cited sites come in the order of a GROUP BY without ORDER BY, and no old caller depends on it; the reader sorts
// them by the UTF-8 bytes of the host, so the order in a file is not part of the old answer.
function byHostBytes([left], [right]) {
  return Buffer.compare(Buffer.from(left), Buffer.from(right));
}

export async function readersOf(database, old) {
  const { sql } = database;
  const { db, storage } = database;
  const { ResearchService } = await old(built('research.service'));
  const { DashboardService } = await old(built('dashboard.service'));
  const { AnswerCohortsService } = await old(built('answer-cohorts.service'));
  const { PlansController } = await old(built('plans.controller'));
  const { answerMeasurements } = await old(built('answer-measurements'));
  const { classifiedAnswers } = await old(built('citation-dataset'));
  const { readOrganicRanks } = await old(built('organic-ranks'));
  const { readSiteAuthority } = await old(built('site-authority'));
  const { citedSites } = await old(built('cited-sites'));
  const { siteMetrics } = await old(built('destination-metrics'));
  const questions = await old(built('buyer-questions.service'));
  const { BuyerQuestionsController } = await old(built('buyer-questions.controller'));
  const { ProductProfilesService } = await old(built('product-profiles.service'));
  const research = new ResearchService(storage, null, null);
  const profiles = new ProductProfilesService(storage, research, null);
  const citedPagesOf = questions.BuyerQuestionsService.prototype;
  const dashboard = new DashboardService(storage, research);
  const cohorts = new AnswerCohortsService(storage, research);
  const rows = async (query) => (await db.execute(query)).rows;

  // Every finding that counts as an answer, with what each step of the old query made of it. `first` says whether it is
  // the first capture; the last four fields exist only for a first capture.
  async function answers({ projectId }) {
    return rows(sql`with ${answerMeasurements(projectId, sql`true`, true)}
      select o.id as "runId", o.ordinal::int as ordinal, o.returned, a.anchor_count::int as "answersInRun", o.selectors,
        o.sample_key as "sampleKey", ${sql.raw(microseconds('o.captured'))} as captured, o.occurrence::int as occurrence,
        o.possible_answers::int as "possibleAnswers", s.id is not null as first,
        ${sql.raw(microseconds('s.measured_at'))} as "measuredAt", s.mentioned, s.cited, s.source_hosts as "sourceHosts"
      from occurrences o join anchors a on a.id = o.id and a.ordinal = o.ordinal
        left join samples s on s.id = o.id and s.ordinal = o.ordinal
      order by o.created_at, o.id, o.ordinal`);
  }

  // The same for the match of a question: which findings are kept, and the bucket of each kept one.
  async function questionsOf({ projectId }) {
    return rows(sql`with scoped_projects as (select id, domain from projects where id = ${projectId}), ${classifiedAnswers}
      select a.id as "runId", a.answer_index::int as "answerIndex", a.returned, a.question, a.engine,
        a.anchors_in_run::int as "answersInRun", a.identity, a.occurrence::int as occurrence, c.id is not null as kept,
        c.metric_count::int as "metricCount", c.coverage_index::int as "coverageIndex", c.coverage, c.zero_owned as "zeroOwned",
        c.positive_owned as "positiveOwned", c.mixed_context as "mixedContext", c.sources::int as sources,
        c.invalid_host as "invalidHost", c.owned, c.competing_index::int as "competingIndex", c.competing_host as "competingHost",
        c.bucket
      from anchors a left join classified c on c.id = a.id and c.answer_index = a.answer_index
      order by a.created_at, a.id, a.answer_index`);
  }

  const since = (days) => new Date(Date.now() - days * 86400000).toISOString();

  const reads = {
    answers,
    questions: questionsOf,
    ranks: ({ projectId, days }) => readOrganicRanks(db, projectId, since(days)),
    authority: ({ projectId, domain }) => readSiteAuthority(db, projectId, domain),
    'site-readings': async ({ projectId, sites, until, projectSite }) => {
      const window = { ...(until ? { until: new Date(until) } : {}), ...(projectSite === undefined ? {} : { projectSite }) };
      return [...(await siteMetrics(db, projectId, new Set(sites), window)).entries()];
    },
    'cited-sites': async ({ projectId }) => [...(await citedSites(db, projectId)).entries()].sort(byHostBytes),
    dashboard: ({ tenant, projectId, days }) => PlansController.prototype.metrics.call({ dashboard }, tenant, projectId, days),
    cohorts: ({ tenant, projectId, query }) => PlansController.prototype.answerCohorts.call({ cohorts }, tenant, projectId,
      query.baselineFrom, query.baselineTo, query.currentFrom, query.currentTo, query.limit, query.offset,
      query.evidenceLimit, query.evidenceOffset),
    // The old check reads the page from the web; here a stand-in reader answers the page the step gives.
    'cited-page-check': ({ tenant, projectId, pageId, competitors = [], page }) => {
      const reader = { document: async (url) => ({ state: page.state, url, body: page.body }) };
      const service = { db, research, profiles, reader, stored: async () => ({ competitors }), citations: citedPagesOf.citations,
        checkPage: citedPagesOf.checkPage };
      return BuyerQuestionsController.prototype.check.call({ questions: service }, tenant, projectId, pageId);
    },
    'other-site-pages': ({ tenant, projectId, competitors = [] }) => {
      const service = { db, stored: async () => ({ competitors }), competitors: citedPagesOf.competitors, citations: citedPagesOf.citations };
      return citedPagesOf.otherSitePages.call(service, tenant, projectId);
    },
    // Through the old controller, so the order in which it reads days, owner, page and project is the old one.
    'cited-pages': ({ tenant, projectId, days, owner, limit, offset, competitors = [], zone }) => {
      const pagesThrough = (reader) => {
        const service = { db: reader, research, stored: async () => ({ competitors }), citations: citedPagesOf.citations,
          citedPages: citedPagesOf.citedPages };
        return BuyerQuestionsController.prototype.pages.call({ questions: service }, tenant, projectId, days, owner, limit, offset);
      };
      if (zone === undefined) return pagesThrough(db);
      // A session in another time zone, for this read only: the database itself stays in UTC.
      return db.transaction(async (session) => {
        await session.execute(sql`select set_config('TimeZone', ${zone}, true)`);
        return pagesThrough(session);
      });
    },
  };
  return reads;
}

// Only a refusal of the old code is an answer; any other failure is a mistake of the scenario and stops the generator.
async function outcomeOf(read, input) {
  try {
    return { output: await read(input) };
  } catch (error) {
    if (typeof error?.getStatus !== 'function') throw error;
    return answerOf(error);
  }
}

function line(value) {
  return JSON.stringify(value);
}

function isRows(value) {
  return Array.isArray(value) && value.length > 1 && value.every((item) => item !== null && typeof item === 'object');
}

function rowsText(rows) {
  return '[\n' + rows.map(line).join(',\n') + '\n]';
}

// One finding or row per line, also inside an answer that is an object, so a difference shows on the line it is on.
function outputText(output) {
  if (isRows(output)) return rowsText(output);
  const isObject = output !== null && typeof output === 'object' && !Array.isArray(output);
  if (!isObject || !Object.values(output).some(isRows)) return line(output);
  const fields = Object.entries(output).map(([key, value]) => JSON.stringify(key) + ':' + (isRows(value) ? rowsText(value) : line(value)));
  return '{' + fields.join(',') + '}';
}

function readText(entry) {
  const { output, ...head } = entry;
  if (output === undefined) return line(entry);
  return line(head).slice(0, -1) + ',"output":' + outputText(output) + '}';
}

function stepText(step) {
  if (step.read) return readText(step);
  const [[key, value]] = Object.entries(step);
  if (!Array.isArray(value)) return line(step);
  return '{' + JSON.stringify(key) + ':[\n' + value.map(line).join(',\n') + '\n]}';
}

export function scenarioText(scenario, steps, coverage) {
  const head = { from: scenario.from, name: scenario.name, note: scenario.note, coverage };
  const parts = Object.entries(head).filter(([, value]) => value !== undefined).map(([key, value]) => JSON.stringify(key) + ': ' + line(value));
  return '{\n' + parts.join(',\n') + ',\n"steps": [\n' + steps.map(stepText).join(',\n') + '\n]\n}\n';
}

// Runs the steps of one scenario in order and keeps what the old code answered to each read.
export async function runScenario(database, reads, during, scenario) {
  const written = [];
  let moment = scenario.moment ?? '2026-06-15T12:00:00.000Z';
  await database.setMoment(moment);
  for (const step of scenario.steps) {
    if (step.moment) {
      moment = step.moment;
      await database.setMoment(moment);
      written.push(step);
    } else if (step.projects) {
      for (const project of step.projects) await insertProject(database.raw, project);
      written.push(step);
    } else if (step.runs) {
      for (const run of step.runs) await insertRun(database.raw, run);
      written.push(step);
    } else if (step.actions) {
      for (const action of step.actions) await insertAction(database.raw, action);
      written.push(step);
    } else if (step.remove) {
      await database.raw.query('delete from research_runs where id = any($1::uuid[])', [step.remove]);
      written.push(step);
    } else {
      const { read, name, ...input } = step;
      const answer = await during({ moment }, () => outcomeOf(reads[read], input));
      written.push({ read, ...(name ? { name } : {}), input, ...answer });
    }
  }
  const coverage = scenario.check ? scenario.check(written) : undefined;
  return scenarioText(scenario, written, coverage);
}
