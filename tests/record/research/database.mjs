// SPDX-License-Identifier: Apache-2.0
// A database of this lane for the old research queries: made on the shared test server, migrated by the old code, with a
// clock that stands where the generator puts it, and dropped at the end.
//
// The old queries ask PostgreSQL for `now()`. A function of that name in the schema `g24clock`, found before the one of
// `pg_catalog` through the search path of this database, answers the moment of `g24clock.moment` instead. The old SQL text
// is not changed. `current_timestamp` cannot be replaced this way; the old code uses it only as the upper end of a window,
// so the made-up data lies either before the standing moment or after the year 2090, never between it and today.
//
// Text order and the reading of times follow the database, so it is made the same way on every server: byte order (locale
// C, UTF-8) and the time zone UTC for every session. The old SQL reads a written time without a zone, and subtracts days
// from `now()`, in the zone of the session.
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const server = process.env.PINLER_TEST_DATABASE_URL ?? 'postgres://postgres:postgres@127.0.0.1:55418/postgres';
// The major version of PostgreSQL the files were made on; the README names the full version.
export const serverMajor = 18;
export const sessionZone = 'UTC';

function databaseUrl(name) {
  const url = new URL(server);
  url.pathname = '/' + name;
  return url.href;
}

const clockSql = [
  'create schema g24clock',
  'create table g24clock.moment (at timestamptz not null)',
  "insert into g24clock.moment values ('2026-06-15T12:00:00Z')",
  'create function g24clock.now() returns timestamptz language sql stable as $$ select at from g24clock.moment $$',
];

// The version as major.minor; a server of another major version is refused.
async function serverVersion(admin) {
  const { rows } = await admin.query("select current_setting('server_version_num')::int as number");
  const { number } = rows[0];
  const major = Math.floor(number / 10000);
  const version = major + '.' + (number % 10000);
  if (major !== serverMajor) throw new Error('The research files are made on PostgreSQL ' + serverMajor + '; this server runs ' + version + '.');
  return version;
}

export async function openDatabase(oldCode) {
  const require = createRequire(join(oldCode, 'apps/api/package.json'));
  const pg = require('pg');
  const name = 'g24_' + process.pid + '_' + Date.now().toString(36);
  const admin = new pg.Client({ connectionString: server });
  await admin.connect();
  const version = await serverVersion(admin);
  await admin.query('create database ' + name + " template template0 locale 'C' encoding 'UTF8'");
  const setup = new pg.Client({ connectionString: databaseUrl(name) });
  await setup.connect();
  for (const statement of clockSql) await setup.query(statement);
  await setup.query('alter database ' + name + ' set search_path = public, g24clock, pg_catalog');
  await setup.query('alter database ' + name + " set timezone = '" + sessionZone + "'");
  await setup.end();

  const saved = { DATABASE_URL: process.env.DATABASE_URL, PINLER_DB_DRIVER: process.env.PINLER_DB_DRIVER };
  process.env.DATABASE_URL = databaseUrl(name);
  delete process.env.PINLER_DB_DRIVER;
  const { ResearchDatabase } = await import(pathToFileURL(join(oldCode, 'apps/api/dist/database.js')).href);
  const storage = await ResearchDatabase.connect();
  const raw = new pg.Client({ connectionString: databaseUrl(name) });
  await raw.connect();
  const drizzle = await import(pathToFileURL(require.resolve('drizzle-orm').replace(/index\.cjs$/, 'index.js')).href);

  async function close() {
    await raw.end();
    await storage.onApplicationShutdown();
    for (const [key, value] of Object.entries(saved)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
    await admin.query('drop database if exists ' + name + ' with (force)');
    await admin.end();
  }

  async function setMoment(at) {
    await raw.query('update g24clock.moment set at = $1::timestamptz', [at]);
  }

  return { name, version, storage, db: storage.db, raw, sql: drizzle.sql, drizzle, setMoment, close };
}

const runColumns = ['id', 'project_id', 'schedule_id', 'request_key', 'provider_id', 'capability', 'input', 'series', 'status',
  'error', 'observations', 'recommendations', 'cost', 'created_at', 'started_at', 'completed_at'];

function jsonText(value, text) {
  if (text !== undefined) return text;
  if (value === undefined) return undefined;
  return JSON.stringify(value);
}

// A run as the old table keeps it. `observationsText` carries findings whose numbers must keep their written form (3.0).
export function runValues(run) {
  return {
    id: run.id, project_id: run.projectId, schedule_id: run.scheduleId ?? null, request_key: run.requestKey ?? null,
    provider_id: run.providerId, capability: run.capability, input: jsonText(run.input ?? {}), series: run.series,
    status: run.status ?? 'completed', error: run.error ?? null, observations: jsonText(run.observations ?? [], run.observationsText),
    recommendations: jsonText(run.recommendations ?? []), cost: run.cost === undefined ? null : jsonText(run.cost),
    created_at: run.createdAt, started_at: run.startedAt ?? null, completed_at: run.completedAt ?? null,
  };
}

export async function insertRun(raw, run) {
  const values = runValues(run);
  const placeholders = runColumns.map((column, index) => {
    const cast = ['input', 'observations', 'recommendations', 'cost'].includes(column) ? '::jsonb' : '';
    return '$' + (index + 1) + cast;
  });
  await raw.query('insert into research_runs (' + runColumns.join(', ') + ') values (' + placeholders.join(', ') + ')',
    runColumns.map((column) => values[column]));
}

export async function insertProject(raw, project) {
  await raw.query('insert into projects (id, tenant, name, domain, market, language, created_at) values ($1, $2, $3, $4, $5, $6, $7)',
    [project.id, project.tenant, project.name, project.domain, project.market, project.language, project.createdAt ?? '2026-01-01T00:00:00Z']);
}

export async function insertAction(raw, action) {
  await raw.query(`insert into actions (id, project_id, run_id, ordinal, title, reason, evidence, priority, status, created_at, updated_at)
    values ($1, $2, $3, $4, $5, $6, $7::jsonb, $8, $9, $10, $10)`, [action.id, action.projectId, action.runId, action.ordinal,
    action.title, action.reason, JSON.stringify(action.evidence ?? []), action.priority ?? 'medium', action.status ?? 'open',
    action.createdAt]);
}
