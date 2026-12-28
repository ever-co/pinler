// SPDX-License-Identifier: Apache-2.0
// Runs the API tests of the old code with the recorder loaded, each file in its own process and with its own database.
//   node tests/record/api/run.mjs --to <folder for the raw lines> [--old <checkout>] [--only <files, with commas>] [--jobs 3]
import { spawn } from 'node:child_process';
import { createWriteStream, existsSync } from 'node:fs';
import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

const here = dirname(fileURLToPath(import.meta.url));
const { values } = parseArgs({ options: {
  to: { type: 'string' },
  old: { type: 'string', default: resolve(here, '../../../../pinler-old') },
  only: { type: 'string' },
  jobs: { type: 'string', default: '3' },
} });
if (!values.to) throw new Error('Name the folder for the raw lines with --to.');
const serverUrl = process.env.PINLER_TEST_DATABASE_URL;
if (!serverUrl) throw new Error('Set PINLER_TEST_DATABASE_URL to a PostgreSQL server where a database can be created.');

const api = join(resolve(values.old), 'apps/api');
const folder = resolve(values.to);
const { Client } = createRequire(join(api, 'package.json'))('pg');
const recorder = pathToFileURL(join(here, 'recorder.mjs')).href;
const ending = '.test.mjs';
const mostTries = 4;

async function onServer(statement) {
  const client = new Client({ connectionString: serverUrl });
  await client.connect();
  try {
    await client.query(statement);
  } finally {
    await client.end();
  }
}

function runTests(name, databaseUrl) {
  const env = { ...process.env, PINLER_RECORD_FOLDER: folder, PINLER_TEST_DATABASE_URL: databaseUrl, NO_COLOR: '1' };
  const log = createWriteStream(join(folder, 'logs', name + '.log'));
  const child = spawn(process.execPath, ['--import', recorder, '--test', 'test/' + name + ending], { cwd: api, env });
  child.stdout.pipe(log, { end: false });
  child.stderr.pipe(log, { end: false });
  return new Promise((done, fail) => {
    child.once('error', fail);
    child.once('close', (code) => log.end(() => done(code === 0)));
  });
}

async function record(name) {
  const database = 'pinler_record_' + process.pid + '_' + name.replaceAll('-', '_').slice(0, 36);
  const databaseUrl = new URL(serverUrl);
  databaseUrl.pathname = '/' + database;
  await onServer('create database ' + database);
  try {
    return await runTests(name, databaseUrl.href);
  } finally {
    await onServer('drop database ' + database + ' with (force)');
  }
}

const wanted = values.only?.split(',');
const all = (await readdir(join(api, 'test'))).filter((file) => file.endsWith(ending)).map((file) => file.slice(0, -ending.length));
const waiting = all.filter((name) => !wanted || wanted.includes(name));
const total = waiting.length;
const results = {};
await mkdir(join(folder, 'logs'), { recursive: true });
for (const name of waiting) await rm(join(folder, name + '.jsonl'), { force: true });

async function work() {
  for (let name = waiting.shift(); name; name = waiting.shift()) {
    const started = Date.now();
    let tries = 0;
    // A few old tests depend on the order of two things that happen at once, and fail now and then without the recorder too.
    do {
      results[name] = await record(name);
      tries += 1;
    } while (!results[name] && tries < mostTries);
    const seconds = Math.round((Date.now() - started) / 1000);
    const outcome = results[name] ? 'passed' : 'FAILED';
    console.info(Object.keys(results).length + '/' + total + ' ' + outcome + ' ' + name + ' ' + seconds + ' s' + (tries > 1 ? ', ' + tries + ' tries' : ''));
  }
}

await Promise.all(Array.from({ length: Number(values.jobs) }, work));
const summary = join(folder, 'results.json');
const earlier = wanted && existsSync(summary) ? JSON.parse(await readFile(summary, 'utf8')) : {};
const outcomes = Object.entries({ ...earlier, ...results }).sort(([left], [right]) => left.localeCompare(right));
await writeFile(summary, JSON.stringify(Object.fromEntries(outcomes), null, 1) + '\n');
const passed = outcomes.filter(([, isPassed]) => isPassed).length;
console.info(passed + ' of ' + outcomes.length + ' test files passed');
if (passed < outcomes.length) process.exitCode = 1;
