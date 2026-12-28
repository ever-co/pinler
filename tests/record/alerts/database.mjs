// SPDX-License-Identifier: Apache-2.0
// A database of this lane for the old alert code: made on the shared test server, migrated by the old code with its
// trigger, with one clock for PostgreSQL and for this process, and dropped at the end.
//
// The old SQL asks PostgreSQL for `now()`, also in the defaults of its columns. A function of that name in the schema
// `g26clock`, found before the one of `pg_catalog` through the search path of this database, answers the moment of
// `g26clock.moment` instead, and `Date` of this process answers the same moment. The old SQL text is not changed.
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const server = process.env.PINLER_TEST_DATABASE_URL ?? 'postgres://postgres:postgres@127.0.0.1:55418/postgres';

function databaseUrl(name) {
  const url = new URL(server);
  url.pathname = '/' + name;
  return url.href;
}

// The major version the files were written on; text order and time handling are those of this version.
export const testedMajor = '18';

const clockSql = [
  'create schema g26clock',
  'create table g26clock.moment (at timestamptz not null)',
  "insert into g26clock.moment values ('2026-08-01T00:00:00Z')",
  'create function g26clock.now() returns timestamptz language sql stable as $$ select at from g26clock.moment $$',
];

// `Date` of this process, standing where the clock is put. Timers keep the real time.
function processClock() {
  const RealDate = globalThis.Date;
  let moment = RealDate.parse('2026-08-01T00:00:00Z');
  class StandingDate extends RealDate {
    constructor(...values) {
      super(...(values.length ? values : [moment]));
    }

    static now() {
      return moment;
    }
  }
  return {
    install: () => {
      globalThis.Date = StandingDate;
    },
    remove: () => {
      globalThis.Date = RealDate;
    },
    set: (milliseconds) => {
      moment = milliseconds;
    },
    get: () => moment,
  };
}

export async function openDatabase(oldPath, oldPackage) {
  const require = createRequire(oldPath('apps/api/package.json'));
  const pg = require('pg');
  oldPackage('apps/api', 'reflect-metadata');
  const name = 'g26_' + process.pid + '_' + Date.now().toString(36);
  const admin = new pg.Client({ connectionString: server });
  await admin.connect();
  const version = (await admin.query('show server_version')).rows[0].server_version;
  if (version.split('.')[0] !== testedMajor) {
    await admin.end();
    throw new Error('The golden files of alerts were written on PostgreSQL ' + testedMajor + ', and this server is ' + version + '.');
  }
  await admin.query('create database ' + name + " template template0 locale 'C' encoding 'UTF8'");
  const setup = new pg.Client({ connectionString: databaseUrl(name) });
  await setup.connect();
  for (const statement of clockSql) await setup.query(statement);
  await setup.query('alter database ' + name + ' set search_path = public, g26clock, pg_catalog');
  await setup.end();

  const kept = { DATABASE_URL: process.env.DATABASE_URL, PINLER_DB_DRIVER: process.env.PINLER_DB_DRIVER };
  process.env.DATABASE_URL = databaseUrl(name);
  delete process.env.PINLER_DB_DRIVER;
  const { ResearchDatabase } = await import(pathToFileURL(oldPath('apps/api/dist/database.js')).href);
  const schema = await import(pathToFileURL(oldPath('apps/api/dist/schema.js')).href);
  const drizzle = await import(pathToFileURL(join(require.resolve('drizzle-orm').replace(/index\.cjs$/, ''), 'index.js')).href);
  const stores = [await ResearchDatabase.connect()];
  const raw = new pg.Client({ connectionString: databaseUrl(name) });
  await raw.connect();
  const clock = processClock();
  clock.install();

  // A second store is a second server on the same database, with its own pool of connections.
  async function anotherStore() {
    const store = await ResearchDatabase.connect();
    stores.push(store);
    return store;
  }

  async function setMoment(iso) {
    const milliseconds = Date.parse(iso);
    clock.set(milliseconds);
    await raw.query('update g26clock.moment set at = $1::timestamptz', [new globalThis.Date(milliseconds).toISOString()]);
  }

  async function tick(milliseconds) {
    await setMoment(new globalThis.Date(clock.get() + milliseconds).toISOString());
  }

  async function close() {
    clock.remove();
    await raw.end();
    for (const store of stores) await store.onApplicationShutdown();
    for (const [key, value] of Object.entries(kept)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
    await admin.query('drop database if exists ' + name + ' with (force)');
    await admin.end();
  }

  return { name, version, url: databaseUrl(name), store: stores[0], db: stores[0].db, raw, schema, drizzle, anotherStore, setMoment,
    tick, now: () => new globalThis.Date(clock.get()).toISOString(), close };
}
