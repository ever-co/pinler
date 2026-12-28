// SPDX-License-Identifier: Apache-2.0
// Starts the built old API (`apps/api/dist/main.js` of the branch `old`) the way an operator does, with module files
// named in its settings, an embedded database in memory and one made-up key. It answers either with the end of the
// process (exit code and the error that ended it) or with a running API to ask.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, readFileSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';

const host = '127.0.0.1';
const readyLimitMs = 240_000;
/** The workspace of the made-up key, as `PINLER_API_KEYS` names it. */
export const tenant = 'acme-team';
/** A made-up key of 43 signs, the length of 32 random bytes in base64url. */
export const apiKey = 'record-operator-modules-key-0000000000000000'.slice(0, 43);
// The ports of the reference app stay free for it.
const reservedPorts = new Set([24310, 24311, 24312, 24313, 24314, 24325]);

async function freePort() {
  for (;;) {
    const server = createServer();
    server.listen(0, host);
    await once(server, 'listening');
    const { port } = server.address();
    server.close();
    if (!reservedPorts.has(port)) return port;
  }
}

function readIfThere(path) {
  if (!existsSync(path)) return null;
  return readFileSync(path, 'utf8');
}

function notesOf(path) {
  const text = readIfThere(path);
  if (text === null) return [];
  return text.split('\n').filter(Boolean);
}

/**
 * `settings` are added to a clean environment. `cwd` is the working folder, the old checkout unless given.
 * Returns `{ ended }` when the process ended by itself, or `{ api }` once it answers.
 */
export async function startOldApi(oldCode, { settings = {}, cwd = oldCode } = {}) {
  const folder = await mkdtemp(join(tmpdir(), 'g34-api-'));
  const errorFile = join(folder, 'error.json');
  const notesFile = join(folder, 'notes.txt');
  const port = await freePort();
  const environment = {
    PATH: process.env.PATH,
    SystemRoot: process.env.SystemRoot,
    TZ: 'UTC',
    // V8 keeps the compiled old code between starts; what the code does stays the same.
    NODE_COMPILE_CACHE: join(tmpdir(), 'g34-node-compile-cache'),
    PINLER_API_KEYS: JSON.stringify({ [tenant]: apiKey }),
    PINLER_DATA_DIR: 'memory://',
    PINLER_API_HOST: host,
    PINLER_API_PORT: String(port),
    RECORD_ERROR_FILE: errorFile,
    RECORD_NOTES_FILE: notesFile,
    RECORD_CASE_FOLDER: folder,
    RECORD_RULES_URL: pathToFileURL(join(oldCode, 'packages/providers/dist/rules.js')).href,
    ...settings,
  };
  const probe = pathToFileURL(join(import.meta.dirname, 'probe.mjs')).href;
  const main = join(oldCode, 'apps/api/dist/main.js');
  const child = spawn(process.execPath, ['--import', probe, main], { cwd, env: environment,
    stdio: ['ignore', 'pipe', 'pipe', 'ipc'], windowsHide: true });
  let stderr = '';
  child.stdout.resume();
  child.stderr.on('data', (part) => (stderr += part));
  const exited = once(child, 'close');
  const address = 'http://' + host + ':' + port;

  async function clean() {
    await rm(folder, { recursive: true, force: true, maxRetries: 5 });
  }

  async function ended() {
    const [code, signal] = await exited;
    const error = readIfThere(errorFile);
    const result = { exit: code ?? signal, error: error === null ? null : JSON.parse(error), stderr, notes: notesOf(notesFile),
      folder };
    await clean();
    return result;
  }

  async function request(method, path, body, headers = {}) {
    const answer = await fetch(address + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { authorization: 'Bearer ' + apiKey, 'content-type': 'application/json', ...headers } });
    const text = await answer.text();
    return { status: answer.status, body: text ? JSON.parse(text) : null };
  }

  async function registries() {
    const answered = once(child, 'message');
    child.send('registries');
    const [answer] = await answered;
    return answer;
  }

  async function stop() {
    if (child.exitCode === null) child.kill();
    await exited;
    await clean();
  }

  const limit = Date.now() + readyLimitMs;
  while (Date.now() < limit) {
    if (child.exitCode !== null || child.signalCode !== null) return { ended: await ended() };
    const ready = await fetch(address + '/v1/writers', { headers: { authorization: 'Bearer ' + apiKey } })
      .then((answer) => answer.ok, () => false);
    if (ready) return { api: { address, folder, request, registries, notes: () => notesOf(notesFile), stop } };
    await wait(250);
  }
  await stop();
  throw new Error('The old API did not answer within four minutes.');
}
