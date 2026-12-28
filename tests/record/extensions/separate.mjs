// SPDX-License-Identifier: Apache-2.0
// Starts a part of the extension generator in a process of its own and hands back what it found.
import { spawn } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const childFile = join(here, 'child.mjs');

// Only what Node needs to start. No key of a supplier, no operator module and no language of this computer.
const kept = ['PATH', 'SystemRoot', 'SYSTEMROOT', 'windir', 'TEMP', 'TMP', 'ComSpec'];

export function cleanEnvironment(extra = {}) {
  const environment = { TZ: 'UTC', LANG: 'en_US.UTF-8', LC_ALL: 'en_US.UTF-8' };
  for (const name of kept) {
    if (process.env[name] !== undefined) environment[name] = process.env[name];
  }
  return { ...environment, ...extra };
}

function finished(child, label) {
  let output = '';
  child.stdout.on('data', (text) => (output += text));
  child.stderr.on('data', (text) => (output += text));
  return new Promise((done, fail) => {
    child.on('error', fail);
    child.on('close', (code) => {
      if (code === 0) done(output);
      else fail(new Error(label + ' stopped with code ' + code + ':\n' + output));
    });
  });
}

// `part` is a file of this folder, `name` the function it exports. `moment` stands the clock still.
export async function inChild(oldCode, part, name, { moment } = {}) {
  const folder = await mkdtemp(join(tmpdir(), 'g22-'));
  const resultFile = join(folder, 'result.json');
  const options = { env: cleanEnvironment(), stdio: ['ignore', 'pipe', 'pipe'], cwd: folder };
  const arguments_ = [childFile, oldCode, join(here, part), name, resultFile, moment ?? ''];
  try {
    await finished(spawn(process.execPath, arguments_, options), part + ' ' + name);
    return JSON.parse(await readFile(resultFile, 'utf8'));
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}

// What a call answered, or the sentence it refused with. A refusal of another type than Error keeps its type.
export async function attempt(act) {
  try {
    return { output: await act() };
  } catch (error) {
    if (!(error instanceof Error)) return { thrown: String(error) };
    const isPlain = error.constructor === Error;
    return isPlain ? { error: error.message } : { error: error.message, type: error.constructor.name };
  }
}
