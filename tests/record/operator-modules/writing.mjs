// SPDX-License-Identifier: Apache-2.0
// T1702: a writing model of an operator in its four uses (article, mini-tool, pitch, submission summary), run by the
// built old API in a child process (`writing-driver.mjs`). The module of the corpus writes down what it received, so
// the record holds both sides: what the API answered and what the module got.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { readFileSync, writeFileSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { corpus, marker } from './marks.mjs';

const uses = ['article', 'mini-tool', 'pitch', 'submission summary'];
const destination = { schemaVersion: 1, revision: 1, id: 'directory:clay-finder', kind: 'directory', name: 'Clay Finder',
  url: 'https://clay-finder.example.com', topics: ['pottery tools'], accepts: ['saas'], method: 'web-form',
  automation: 'prepared', form: { url: 'https://clay-finder.example.com/submit' }, policy: { generatedText: 'allowed' },
  verifiedAt: '2026-12-07', staleAfterDays: 365 };

// Ids and times change from run to run; each distinct value becomes a numbered mark, so equal values stay equal.
function numbered(value) {
  const seen = new Map();
  const patterns = [
    ['id', /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi],
    ['time', /\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z/g],
  ];
  let text = JSON.stringify(value);
  for (const [kind, pattern] of patterns) {
    text = text.replace(pattern, (found) => {
      const key = kind + ':' + found;
      if (!seen.has(key)) seen.set(key, '<' + kind + ':' + ([...seen.keys()].filter((name) => name.startsWith(kind)).length + 1) + '>');
      return seen.get(key);
    });
  }
  return JSON.parse(text);
}

export async function drive(oldCode, folder) {
  const destinationFile = join(folder, 'clay-finder.json');
  writeFileSync(destinationFile, JSON.stringify(destination));
  const resultFile = join(folder, 'result.json');
  const environment = {
    PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, TZ: 'UTC',
    NODE_COMPILE_CACHE: join(tmpdir(), 'g34-node-compile-cache'),
    PINLER_WRITER_MODULES: join(corpus, 'writer-recording.cjs'),
    PINLER_API_KEYS: JSON.stringify({ 'acme-team': 'record-writing-team-key-000000000000000000', 'acme-other': 'record-writing-other-key-00000000000000000' }),
    PINLER_CREDENTIALS_SECRET: 'cmVjb3JkLXdyaXRpbmctbWFkZS11cC1zZWNyZXQtMDA',
    PINLER_DATA_DIR: join(folder, 'data'),
    PINLER_DESTINATION_FILES: destinationFile,
    RECORD_OLD_CODE: oldCode, RECORD_CASE_FOLDER: folder, RECORD_NOTES_FILE: join(folder, 'notes.txt'),
    RECORD_RESULT_FILE: resultFile,
  };
  const child = spawn(process.execPath, [join(import.meta.dirname, 'writing-driver.mjs')], { cwd: oldCode, env: environment,
    stdio: ['ignore', 'ignore', 'pipe'], windowsHide: true });
  let stderr = '';
  child.stderr.on('data', (part) => (stderr += part));
  const [code] = await once(child, 'close');
  if (code !== 0) throw new Error('The writing driver ended with ' + code + ':\n' + stderr.slice(-4000));
  return JSON.parse(readFileSync(resultFile, 'utf8'));
}

// A pitch answers with the whole pitch, its job in `writing`; the other jobs answer with the job itself.
function stateOf(job) {
  return job?.writing?.state ?? job?.state;
}

// A record that shows less than its name says stops the generator.
function proveWriting(results) {
  for (const use of uses) {
    const written = results.find((result) => result.name === use + ': written with the saved key');
    const state = stateOf(written.job);
    if (written.status >= 300 || (written.job && state !== 'done')) {
      throw new Error(use + ' was not written: ' + JSON.stringify(written.job ?? written.answered).slice(0, 2000));
    }
    if (!written.calls.some((call) => call.call === 'complete')) throw new Error(use + ' never reached the module.');
  }
  const stopped = results.find((result) => result.name === 'article: the API stops while the model writes');
  if (stateOf(stopped.job) !== 'failed') throw new Error('The stopped article did not fail: ' + JSON.stringify(stopped.job));
}

/** Writes `writing.json`. Returns the count of cases. */
export async function writingFiles(tools) {
  const oldCode = tools.oldPath('.');
  const marked = marker(oldCode);
  const folder = await mkdtemp(join(tmpdir(), 'g34-writing-'));
  try {
    const results = await drive(oldCode, folder);
    proveWriting(results);
    const kept = numbered(JSON.parse(marked(JSON.stringify(results), folder)));
    const from = ['apps/api/src/content-writing.service.ts', 'apps/api/src/content-tool-writing.service.ts',
      'apps/api/src/pitches.service.ts', 'apps/api/src/submissions.service.ts', 'apps/api/src/connections.service.ts',
      'packages/providers/src/writers.ts'];
    const text = JSON.stringify({ from, module: 'tests/record/operator-modules/corpus/writer-recording.cjs', cases: kept }, null, 1);
    tools.file('writing.json', text + '\n');
    return { writing: kept.length };
  } finally {
    await rm(folder, { recursive: true, force: true, maxRetries: 5 });
  }
}
