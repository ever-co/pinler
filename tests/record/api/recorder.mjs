// SPDX-License-Identifier: Apache-2.0
// Loaded with --import into the old API tests. It writes down every request their server received and what it answered,
// and changes neither. The raw lines hold real ids and times; examples.mjs turns them into repeatable examples.
import { Server } from 'node:http';
import { mkdirSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { beforeEach } from 'node:test';

const folder = process.env.PINLER_RECORD_FOLDER;
const requestHeaders = ['accept', 'authorization', 'content-type', 'cookie', 'idempotency-key', 'if-none-match', 'origin',
  'x-forwarded-for', 'x-pinler-auth-relay'];
const answerHeaders = ['cache-control', 'content-disposition', 'content-type', 'location', 'retry-after', 'set-cookie',
  'www-authenticate', 'x-robots-tag'];
const settingName = /^(PINLER_|DATABASE_URL$)/;

// Taken before a test can put its own clock in place.
const lines = [{ recordedAt: new Date().toISOString() }];
const servers = new Map();
let currentTest = '';

// The tests also start small servers of their own, to stand in for other sites. Only the API is an Express application.
function isApi(server) {
  const [listener] = server.listeners('request');
  return typeof listener?.handle === 'function' && typeof listener.set === 'function';
}

function numberOf(server) {
  if (!servers.has(server)) {
    const settings = Object.entries(process.env).filter(([name]) => settingName.test(name) && !name.startsWith('PINLER_RECORD_'));
    servers.set(server, { number: servers.size + 1, settings: Object.fromEntries(settings) });
    lines.push({ server: servers.size, settings: Object.fromEntries(settings) });
  }
  return servers.get(server).number;
}

const picked = (headers, names) => Object.fromEntries(names.flatMap((name) => {
  const value = headers[name];
  return value === undefined ? [] : [[name, value]];
}));

function watch(server, request, response) {
  const line = { server: numberOf(server), test: currentTest, method: request.method, url: request.url,
    headers: picked(request.headers, requestHeaders) };
  // Kept in the order requests arrive, because answers to requests sent together come back in any order.
  lines.push(line);
  const asked = [];
  const push = request.push;
  request.push = function pushAndKeep(chunk, encoding) {
    if (chunk) asked.push(Buffer.from(chunk, encoding));
    return push.call(this, chunk, encoding);
  };
  const answered = [];
  const keep = (chunk, encoding) => {
    const isData = typeof chunk === 'string' || chunk instanceof Uint8Array;
    if (isData) answered.push(Buffer.from(chunk, typeof encoding === 'string' ? encoding : undefined));
  };
  const { write, end } = response;
  response.write = function writeAndKeep(chunk, encoding, done) {
    keep(chunk, encoding);
    return write.call(this, chunk, encoding, done);
  };
  response.end = function endAndKeep(chunk, encoding, done) {
    // `end` may hand its text to `write`, which would keep it twice.
    response.write = write;
    keep(chunk, encoding);
    return end.call(this, chunk, encoding, done);
  };
  response.once('close', () => {
    line.body = Buffer.concat(asked).toString('base64');
    line.status = response.statusCode;
    line.finished = response.writableFinished;
    line.answerHeaders = picked(response.getHeaders(), answerHeaders);
    line.answer = Buffer.concat(answered).toString('base64');
  });
}

// The runner itself is a process too, and only its children hold tests.
const holdsTests = Boolean(folder && process.env.NODE_TEST_CONTEXT);
if (holdsTests) {
  const emit = Server.prototype.emit;
  Server.prototype.emit = function emitAndWatch(event, ...values) {
    if (event === 'request' && isApi(this)) watch(this, ...values);
    return emit.call(this, event, ...values);
  };
  beforeEach((context) => { currentTest = context.fullName ?? context.name; });
  process.once('exit', () => {
    if (!servers.size) return;
    mkdirSync(folder, { recursive: true });
    const name = basename(process.argv[1]).replace(/\.test\.mjs$/, '');
    writeFileSync(join(folder, name + '.jsonl'), lines.map((line) => JSON.stringify(line)).join('\n') + '\n');
  });
}
