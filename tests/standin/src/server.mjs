// SPDX-License-Identifier: Apache-2.0
import { once } from 'node:events';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createServer as createSecureServer } from 'node:https';
import { join } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { ExchangeBook } from './exchanges.mjs';
import { createMailbox } from './mailbox.mjs';

// The address the server under test meant to call. Requests without it were sent to the stand-in itself.
export const addressHeader = 'x-standin-url';
const controlPath = '/_standin/';

async function readBody(request) {
  const chunks = [];
  for await (const chunk of request) chunks.push(chunk);
  return Buffer.concat(chunks).toString('utf8');
}

function sendJson(response, status, value) {
  response.writeHead(status, { 'content-type': 'application/json' });
  response.end(JSON.stringify(value));
}

function gateKeeper() {
  const gates = new Map();
  const gate = (name) => {
    if (!gates.has(name)) gates.set(name, Promise.withResolvers());
    return gates.get(name);
  };
  return { passed: (name) => gate(name).promise, release: (name) => gate(name).resolve() };
}

async function answerBody(exchange) {
  const { json, text, file } = exchange.answer;
  if (json !== undefined) return { body: JSON.stringify(json), type: 'application/json' };
  if (file !== undefined) return { body: await readFile(join(exchange.folder, file)), type: 'application/octet-stream' };
  return { body: text ?? '', type: 'text/html; charset=utf-8' };
}

/**
 * With `secure`, a key and a certificate, the stand-in is also there over https, as `secureOrigin`. A server under test that
 * is led there by name for another site gets the answer described for the address it asked.
 * @param {{ port?: number, mailPort?: number, files?: string[], secure?: { key: string, cert: string } | null }} [options]
 */
export async function startStandIn({ port = 0, mailPort = 0, files = [], secure = null } = {}) {
  const book = new ExchangeBook();
  await book.load(files);
  const mailbox = createMailbox();
  const gates = gateKeeper();
  const received = [];

  // What no exchange describes may belong to a part of the stand-in that remembers.
  function builtAnswer(seen) {
    for (const [source, part] of [['identity provider', book.identity], ['code host', book.codeHost]]) {
      const found = part.take(seen);
      if (found) return { source, ...found };
    }
    return null;
  }

  async function answerOutside(request, response, body) {
    const own = (request.socket.encrypted ? 'https://' : 'http://') + request.headers.host;
    const seen = { method: request.method, url: request.headers[addressHeader] ?? own + request.url, headers: request.headers, body };
    const exchange = book.take(seen);
    const built = exchange ? null : builtAnswer({ ...seen, own });
    const status = built?.status ?? (exchange ? (exchange.answer.status ?? 200) : 501);
    received.push({ ...seen, at: new Date().toISOString(), exchange: exchange?.name ?? built?.source ?? null, status });
    if (built) {
      response.writeHead(built.status, { 'content-type': 'application/json', ...built.headers });
      return response.end(JSON.stringify(built.json));
    }
    if (!exchange) {
      return sendJson(response, 501, { message: 'Nobody described this request: ' + seen.method + ' ' + seen.url,
        known: book.names() });
    }
    if (exchange.delayMs) await wait(exchange.delayMs);
    if (exchange.gate) await gates.passed(exchange.gate);
    const { body: content, type } = await answerBody(exchange);
    response.writeHead(status, { 'content-type': type, ...exchange.answer.headers });
    response.end(content);
  }

  function control(request, response, body) {
    const url = new URL(request.url, 'http://standin');
    const [subject, name, action] = url.pathname.slice(controlPath.length).split('/').map(decodeURIComponent);
    const call = request.method + ' ' + subject;
    if (call === 'GET health') return sendJson(response, 200, { status: 'ok', exchanges: book.exchanges.length });
    if (call === 'GET received') return sendJson(response, 200, received);
    if (call === 'GET unknown') return sendJson(response, 200, received.filter((entry) => entry.exchange === null));
    if (call === 'GET mail') return sendJson(response, 200, mailbox.messages);
    if (call === 'GET txt') return sendJson(response, 200, book.txtRecords.get(name) ?? null);
    if (call === 'POST exchanges') {
      book.add(JSON.parse(body), '.');
      return sendJson(response, 201, { exchanges: book.exchanges.length });
    }
    if (call === 'POST identity') {
      book.identity.change(name, JSON.parse(body));
      return sendJson(response, 200, { changed: name });
    }
    if (call === 'POST gates' && action === 'release') {
      gates.release(name);
      return sendJson(response, 200, { released: name });
    }
    return sendJson(response, 404, { message: 'The stand-in has no such control.' });
  }

  async function answer(request, response) {
    try {
      const body = await readBody(request);
      const controlled = request.url.startsWith(controlPath) && !request.headers[addressHeader];
      if (controlled) control(request, response, body);
      else await answerOutside(request, response, body);
    } catch (error) {
      sendJson(response, 500, { message: error.message });
    }
  }

  const server = createServer(answer);
  const secureServer = secure ? createSecureServer(secure, answer) : null;
  server.listen(port, '127.0.0.1');
  secureServer?.listen(0, '127.0.0.1');
  mailbox.server.listen(mailPort, '127.0.0.1');
  const parts = [server, mailbox.server, secureServer].filter((part) => part !== null);
  await Promise.all(parts.map((part) => once(part, 'listening')));

  function close() {
    server.closeAllConnections();
    secureServer?.closeAllConnections();
    return Promise.all(parts.map((part) => new Promise((done) => part.close(done))));
  }
  return { origin: 'http://127.0.0.1:' + server.address().port,
    secureOrigin: secureServer ? 'https://127.0.0.1:' + secureServer.address().port : null,
    mailUrl: 'smtp://127.0.0.1:' + mailbox.server.address().port, received, messages: mailbox.messages, book, close };
}
