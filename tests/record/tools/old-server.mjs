// SPDX-License-Identifier: Apache-2.0
// The old tool server, running in front of a stand-in for the API. The stand-in writes down what it is asked and holds
// no data, so a recording needs no database and no supplier.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';

const host = '127.0.0.1';
const readyLimitMs = 60_000;
/** The revision of the protocol the recorder speaks. */
export const revision = '2025-11-25';
export const usualHeaders = { accept: 'application/json, text/event-stream', 'content-type': 'application/json', 'mcp-protocol-version': revision };
/** What the stand-in answers when a call says nothing else. */
export const plainAnswer = { status: 200, body: { ok: true } };
/** The kinds of caller, by the word each one sends as its key. */
export const callers = ['operator', 'read', 'research'];

const settingsPath = /^\/v1\/providers\/[^/]+\/settings$/;
const supplierSettings = { credentialFields: [
  { name: 'property', secret: false }, { name: 'region', secret: false }, { name: 'token', secret: true },
] };

async function readAll(stream) {
  const parts = [];
  for await (const part of stream) parts.push(part);
  return Buffer.concat(parts).toString('utf8');
}

function keyAnswer(request) {
  const caller = request.headers.authorization?.slice('Bearer '.length);
  const limited = caller === 'read' || caller === 'research';
  return { status: 200, headers: limited ? { 'x-pinler-integration-scope': caller } : {}, body: [] };
}

// `never` leaves the request open, `closed` ends the connection without a word.
function reply(request, response, answer) {
  if (answer === 'never') return;
  if (answer === 'closed') {
    request.socket.destroy();
    return;
  }
  const text = typeof answer.body === 'string' ? answer.body : JSON.stringify(answer.body);
  response.writeHead(answer.status, { 'content-type': 'application/json', ...answer.headers }).end(text);
}

// Every message to the tool server first asks for the list of suppliers, to prove the key. That request is no part of a tool.
function startStandIn() {
  const state = { asked: [], checks: [], open: false, check: undefined, answer: plainAnswer };
  const server = createServer(async (request, response) => {
    const body = await readAll(request);
    const { 'x-recorder-wait': waitMs, ...headers } = request.headers;
    const seen = { method: request.method, path: request.url, headers, body, waitSeconds: Number(waitMs) / 1000 };
    if (state.open) {
      state.open = false;
      state.checks.push(seen);
      reply(request, response, state.check ?? keyAnswer(request));
      return;
    }
    state.asked.push(seen);
    const isSettings = request.method === 'GET' && settingsPath.test(request.url);
    reply(request, response, isSettings ? { status: 200, body: supplierSettings } : state.answer);
  });
  return { server, state };
}

async function listen(server) {
  server.listen(0, host);
  await once(server, 'listening');
  return server.address().port;
}

async function freePort() {
  const server = createServer();
  const port = await listen(server);
  server.close();
  return port;
}

async function waitUntilReady(address, child) {
  const limit = Date.now() + readyLimitMs;
  while (Date.now() < limit) {
    if (child.exitCode !== null) throw new Error('The old tool server ended with code ' + child.exitCode + '.');
    const ready = await fetch(address + '/health').then((answer) => answer.ok, () => false);
    if (ready) return;
    await wait(100);
  }
  throw new Error('The old tool server did not answer within a minute.');
}

/**
 * Starts both and gives what a recording needs: `send` sends any request, `message` one message of the protocol,
 * `call` uses a tool, `stop` ends them.
 */
export async function startOldServer(oldCode, settings = {}) {
  const { server, state } = startStandIn();
  const apiPort = await listen(server);
  const port = await freePort();
  // As in the container: in production the server tells no path of this computer in an error.
  const environment = { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, NODE_ENV: 'production',
    PINLER_API_URL: 'http://' + host + ':' + apiPort + '/v1', PINLER_MCP_HOST: host, PINLER_MCP_PORT: String(port),
    PINLER_PUBLIC_URL: 'https://app.example.com', ...settings };
  const inside = pathToFileURL(join(import.meta.dirname, 'inside-old-server.mjs')).href;
  const child = spawn(process.execPath, ['--import', inside, 'dist/main.js'], { cwd: join(oldCode, 'apps/mcp'), env: environment,
    stdio: 'ignore', windowsHide: true });
  const address = 'http://' + host + ':' + port;
  await waitUntilReady(address, child);

  /** `check` is the answer to the check of the key, `api` the one to the request of a tool. */
  async function send({ method = 'POST', path = '/mcp', headers = {}, body }, { check, api = plainAnswer } = {}) {
    Object.assign(state, { asked: [], checks: [], open: true, check, answer: api });
    const answer = await fetch(address + path, { method, headers, body, redirect: 'manual' });
    const text = await answer.text();
    return { status: answer.status, headers: Object.fromEntries(answer.headers), text, checks: state.checks, asked: state.asked };
  }

  async function message(caller, method, params, answers) {
    const body = JSON.stringify({ jsonrpc: '2.0', id: 1, method, params });
    const answer = await send({ headers: { ...usualHeaders, authorization: 'Bearer ' + caller }, body }, answers);
    if (answer.status !== 200) throw new Error(method + ' answered ' + answer.status + ': ' + answer.text);
    return { ...JSON.parse(answer.text), asked: answer.asked };
  }

  const call = (name, input, { caller = 'operator', ...answers } = {}) => message(caller, 'tools/call', { name, arguments: input }, answers);

  async function stop() {
    const ended = once(child, 'exit');
    child.kill();
    await ended;
    server.close();
    server.closeAllConnections();
  }
  return { address, send, message, call, stop };
}
