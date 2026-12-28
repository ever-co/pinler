// SPDX-License-Identifier: Apache-2.0
// The exchange files: which request gets which answer. The first exchange that fits answers. What can make one step aside:
//   times    it answers this often and then no more
//   after    it answers only once the exchange of this name has answered
//   delayMs  its answer takes this long
//   gate     its answer waits until a test opens the gate of this name
import { readFile, readdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { isDeepStrictEqual } from 'node:util';
import { CodeHost } from './code-host.mjs';
import { IdentityProviders } from './identity.mjs';

const fileMembers = new Set(['about', 'exchanges', 'dns', 'codeHost', 'identity']);
const exchangeMembers = new Set(['name', 'request', 'answer', 'times', 'after', 'delayMs', 'gate']);
const requestMembers = new Set(['method', 'url', 'query', 'headers', 'body', 'bodyIncludes']);
const answerMembers = new Set(['status', 'headers', 'json', 'text', 'file']);
const bodyKinds = ['json', 'text', 'file'];

function refuseUnknown(value, allowed, where) {
  for (const member of Object.keys(value)) {
    if (!allowed.has(member)) throw new Error(where + ' has the unknown member "' + member + '".');
  }
}

function checkCount(value, where, smallest) {
  if (value === undefined) return;
  const valid = Number.isSafeInteger(value) && value >= smallest;
  if (!valid) throw new Error(where + ' must be a whole number of ' + smallest + ' or more.');
}

export function parseExchange(value, folder = '.') {
  const name = value.name;
  if (typeof name !== 'string' || !name) throw new Error('An exchange needs a name.');
  const where = 'The exchange "' + name + '"';
  refuseUnknown(value, exchangeMembers, where);
  if (typeof value.request?.url !== 'string') throw new Error(where + ' needs request.url.');
  if (!value.answer) throw new Error(where + ' needs an answer.');
  refuseUnknown(value.request, requestMembers, where + ', request,');
  refuseUnknown(value.answer, answerMembers, where + ', answer,');
  const bodies = bodyKinds.filter((kind) => value.answer[kind] !== undefined);
  if (bodies.length > 1) throw new Error(where + ' answers with more than one of json, text and file.');
  checkCount(value.times, where + ', times,', 1);
  checkCount(value.delayMs, where + ', delayMs,', 0);
  return { ...value, folder, served: 0 };
}

// Every member of the pattern must be in the value. Lists must have the same length.
export function contains(value, pattern) {
  if (pattern === null || typeof pattern !== 'object') return isDeepStrictEqual(value, pattern);
  if (value === null || typeof value !== 'object') return false;
  if (Array.isArray(pattern)) {
    if (!Array.isArray(value) || value.length !== pattern.length) return false;
    return pattern.every((item, index) => contains(value[index], item));
  }
  return Object.entries(pattern).every(([key, item]) => contains(value[key], item));
}

// `*` stands for any run of characters inside an address.
function addressMatches(pattern, address) {
  if (!pattern.includes('*')) return pattern === address;
  const escaped = pattern.split('*').map((part) => part.replace(/[.+?^${}()|[\]\\]/g, '\\$&'));
  return new RegExp('^' + escaped.join('.*') + '$').test(address);
}

function parseJson(text) {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

export function matches(exchange, request) {
  const wanted = exchange.request;
  const url = new URL(request.url);
  const direct = wanted.url.startsWith('/');
  const address = direct ? url.pathname : url.origin + url.pathname;
  if (request.method !== (wanted.method ?? 'GET')) return false;
  if (!addressMatches(wanted.url, address)) return false;
  const query = Object.fromEntries(url.searchParams);
  if (wanted.query && !contains(query, wanted.query)) return false;
  if (wanted.headers && !contains(request.headers, wanted.headers)) return false;
  if (wanted.body !== undefined && !contains(parseJson(request.body), wanted.body)) return false;
  return (wanted.bodyIncludes ?? []).every((text) => request.body.includes(text));
}

async function exchangeFiles(path) {
  if (path.endsWith('.json')) return [path];
  const entries = await readdir(path, { recursive: true });
  return entries.filter((entry) => entry.endsWith('.exchanges.json')).sort().map((entry) => join(path, entry));
}

export class ExchangeBook {
  exchanges = [];
  txtRecords = new Map();
  codeHost = new CodeHost();
  identity = new IdentityProviders();

  add(document, folder) {
    refuseUnknown(document, fileMembers, 'The exchange file');
    const added = (document.exchanges ?? []).map((value) => parseExchange(value, folder));
    this.exchanges.push(...added);
    for (const [host, records] of Object.entries(document.dns ?? {})) this.txtRecords.set(host, records);
    if (document.codeHost) this.codeHost.add(document.codeHost);
    if (document.identity) this.identity.add(document.identity);
  }

  async load(paths) {
    for (const path of paths) {
      for (const file of await exchangeFiles(resolve(path))) {
        try {
          this.add(JSON.parse(await readFile(file, 'utf8')), dirname(file));
        } catch (error) {
          throw new Error(file + ': ' + error.message);
        }
      }
    }
    const names = new Set(this.exchanges.map(({ name }) => name));
    const lost = this.exchanges.find(({ after }) => after !== undefined && !names.has(after));
    if (lost) throw new Error('The exchange "' + lost.name + '" waits for "' + lost.after + '", and no exchange has that name.');
  }

  take(request) {
    const hasAnswered = (name) => this.exchanges.some((exchange) => exchange.name === name && exchange.served > 0);
    const isLeft = ({ times, served }) => times === undefined || served < times;
    const isDue = ({ after }) => after === undefined || hasAnswered(after);
    const found = this.exchanges.find((exchange) => isLeft(exchange) && isDue(exchange) && matches(exchange, request));
    if (found) found.served += 1;
    return found;
  }

  names() {
    return this.exchanges.map(({ name, request }) => name + ': ' + (request.method ?? 'GET') + ' ' + request.url);
  }
}
