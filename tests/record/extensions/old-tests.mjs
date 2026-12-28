// SPDX-License-Identifier: Apache-2.0
// Runs old test files of the providers twice with `record-hooks.mjs` loaded and keeps what both runs agree on. A value
// that differs between the runs (a time, an id, a duration) becomes a numbered mark, as the recorder of the API does.
import { spawn } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, isAbsolute, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { markBook, writtenIn } from '../api/marks.mjs';
import { cleanEnvironment } from './separate.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const hooks = pathToFileURL(join(here, 'record-hooks.mjs')).href;

function finished(child, label) {
  let output = '';
  child.stdout.on('data', (text) => (output += text));
  child.stderr.on('data', (text) => (output += text));
  return new Promise((done, fail) => {
    child.on('error', fail);
    child.on('close', (code) => {
      if (code === 0) done(output);
      else fail(new Error(label + ' failed with code ' + code + ':\n' + output.slice(-4000)));
    });
  });
}

// One run of one old test file, in the folder of its package, as `node --test` ran it there. A run of this folder
// (an absolute path) runs from the old checkout, which it finds in G22_OLD_CODE.
async function recordOnce(oldCode, testFile) {
  const folder = await mkdtemp(join(tmpdir(), 'g22-record-'));
  const recordFile = join(folder, 'record.json');
  const isRun = isAbsolute(testFile);
  const packageFolder = isRun ? oldCode : join(oldCode, dirname(dirname(testFile)));
  const testPath = isRun ? testFile : join(oldCode, testFile);
  const settings = { G22_RECORD_FILE: recordFile, G22_OLD_CODE: oldCode, TMP: folder, TEMP: folder };
  const options = { cwd: packageFolder, env: cleanEnvironment(settings), stdio: ['ignore', 'pipe', 'pipe'] };
  try {
    await finished(spawn(process.execPath, ['--import', hooks, testPath], options), testFile);
    return JSON.parse(await readFile(recordFile, 'utf8'));
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}

async function sourceOf(oldCode, files) {
  const texts = await Promise.all(files.map((file) => readFile(isAbsolute(file) ? file : join(oldCode, file), 'utf8')));
  return texts.join('\n');
}

// Members that measure the run itself. Two runs can agree on them by chance, so they always read as one mark.
const measured = new Set(['elapsedMs']);

function withoutMeasures(value) {
  if (value === null || typeof value !== 'object') return value;
  if (Array.isArray(value)) return value.map(withoutMeasures);
  return Object.fromEntries(Object.entries(value).map(([name, member]) => {
    const isMeasure = measured.has(name) && typeof member === 'number';
    return [name, isMeasure ? '<' + name + '>' : withoutMeasures(member)];
  }));
}

// Values the old code, its tests and the runs of this folder write themselves never become marks. A date both runs
// share is otherwise counted from the day of the recording, so a date written in the code must be found here, or the
// file changes the next day. `written` adds values a test builds from parts.
export async function recordOldTest(oldCode, testFile, sources, { inTurn = false, written = [] } = {}) {
  const runs = [];
  if (inTurn) {
    runs.push(await recordOnce(oldCode, testFile));
    runs.push(await recordOnce(oldCode, testFile));
  } else {
    runs.push(...(await Promise.all([recordOnce(oldCode, testFile), recordOnce(oldCode, testFile)])));
  }
  const [first, second] = runs.map(withoutMeasures);
  const isWritten = writtenIn((await sourceOf(oldCode, [testFile, ...sources])) + '\n' + written.join('\n'));
  const book = markBook({ isWritten, recordedAt: new Date().toISOString() });
  return book.json(first, second);
}
