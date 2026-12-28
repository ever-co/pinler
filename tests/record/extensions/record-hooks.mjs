// SPDX-License-Identifier: Apache-2.0
// Loaded with `node --import` before one old test file of the providers. While the old test runs unchanged, it writes
// down each call of an old entry point the test makes (provider runs, plans, the audit, the sitemap reader, the free
// keyword lookup, the writing model) with its input, its result or refusal, and every request the old code sent on the
// way with the answer the test gave it. The list goes to the file named in G22_RECORD_FILE when the process ends.
import { AsyncLocalStorage } from 'node:async_hooks';
import { writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';

const recordFile = process.env.G22_RECORD_FILE;
const store = new AsyncLocalStorage();
const tests = [];

// Old entry points, by the end of their file name: [exported name, where the page reader is among the arguments].
const entryPoints = {
  'packages/providers/dist/index.js': [['runProvider'], ['planMetering'], ['auditServedPages', 2]],
  'packages/providers/dist/audit.js': [['pageAudit.run', 3]],
  'packages/providers/dist/sitemaps.js': [['sitemapPages', 'options']],
  'packages/providers/dist/dataforseo.js': [['keywordOverview']],
  'packages/providers/dist/writers.js': [['runWriter']],
  'apps/api/dist/google-oauth.service.js': [['GoogleOAuthService.prototype.start'], ['GoogleOAuthService.prototype.complete'],
    ['GoogleOAuthService.prototype.properties']],
  'apps/api/dist/github-reader.js': ['repository', 'facts', 'file', 'head', 'exists', 'thread', 'mentions']
    .map((name) => ['GitHubReader.prototype.' + name]),
  'apps/api/dist/github-account.js': ['identify', 'fork', 'branchHead', 'ensureBranch', 'readFile', 'writeFile', 'repository',
    'deleteFile', 'pullState', 'findPull', 'openPull', 'retitlePull', 'findIssue', 'openIssue'].map((name) => ['GitHubAccount.prototype.' + name]),
  'apps/api/dist/listing-reader.js': [['ListingReader.prototype.document'], ['ListingReader.prototype.page'], ['productLink'],
    ['indexable'], ['productAddresses'], ['unqueried']],
};
// Old code whose own fetch calls are recorded.
const recordedCode = ['/packages/providers/dist/', '/apps/api/dist/'];
const importsFetch = /import\s*\{[^}]*\bfetch\b[^}]*\}\s*from/;
// Old tests, and the runs of this folder that drive the fixture transports of old tests.
const fromOldTest = /\/(packages\/providers\/test|apps\/api\/test|tests\/record\/extensions\/runs)\//;

function plain(value, seen = new WeakSet()) {
  if (value === undefined) return null;
  if (typeof value === 'function') return '<function>';
  if (typeof value === 'bigint') return String(value);
  if (value === null || typeof value !== 'object') return value;
  if (value instanceof URL) return value.href;
  if (value instanceof Headers) return Object.fromEntries(value);
  if (value instanceof AbortSignal) return '<signal>';
  if (value instanceof Error) return { error: value.message };
  if (value instanceof Map) return [...value].map((entry) => plain(entry, seen));
  if (value instanceof Set) return [...value].map((entry) => plain(entry, seen));
  if (ArrayBuffer.isView(value)) return new TextDecoder().decode(value);
  if (seen.has(value)) return '<cycle>';
  seen.add(value);
  if (Array.isArray(value)) return value.map((member) => plain(member, seen));
  return Object.fromEntries(Object.entries(value).filter(([, member]) => member !== undefined)
    .map(([name, member]) => [name, plain(member, seen)]));
}

function bodyText(body) {
  if (body === undefined || body === null) return null;
  if (typeof body === 'string') return body;
  if (body instanceof URLSearchParams) return body.toString();
  if (ArrayBuffer.isView(body) || body instanceof ArrayBuffer) return new TextDecoder().decode(body);
  return '<' + (body.constructor?.name ?? typeof body) + '>';
}

// Text as JSON where it is JSON, so a recorded answer reads as the data the old code parsed.
// A long text of one repeated character, such as an answer over a byte limit, is written the way the inputs write it.
const isRepeated = (text) => text.length > 65_536 && text === text[0].repeat(text.length);

// The same inside parsed JSON: a member padded past a byte limit is written as { $repeat, count } in its place.
function withRepeats(value) {
  if (typeof value === 'string') return isRepeated(value) ? { $repeat: value[0], count: value.length } : value;
  if (Array.isArray(value)) return value.map(withRepeats);
  if (value === null || typeof value !== 'object') return value;
  return Object.fromEntries(Object.entries(value).map(([name, member]) => [name, withRepeats(member)]));
}

function readable(text, contentType = '') {
  if (text === null) return { text: null };
  if (isRepeated(text)) return { text: { $repeat: text[0], count: text.length } };
  const looksJson = /json/i.test(contentType) || /^\s*[[{]/.test(text);
  if (!looksJson) return { text };
  try {
    return { json: withRepeats(JSON.parse(text)) };
  } catch {
    return { text };
  }
}

function requestOf(input, init = {}) {
  const isRequest = input instanceof Request;
  const url = isRequest ? input.url : String(input);
  const method = (init.method ?? (isRequest ? input.method : 'GET')).toUpperCase();
  const headers = Object.fromEntries(new Headers(init.headers ?? (isRequest ? input.headers : undefined)));
  const body = bodyText(init.body);
  return { method, url, headers, ...(body !== null && { body: readable(body, headers['content-type']) }) };
}

// Headers the HTTP server of a test adds by itself: the second of the answer and the state of the connection.
const serverHeaders = new Set(['date', 'connection', 'keep-alive', 'transfer-encoding']);
const answerHeaders = (entries) => Object.fromEntries([...entries].filter(([name]) => !serverHeaders.has(name.toLowerCase())));

async function recordFetch(call, target, input, init) {
  const exchange = { request: requestOf(input, init) };
  call.exchanges.push(exchange);
  let response;
  try {
    response = await target(input, init);
  } catch (error) {
    exchange.failure = error instanceof Error ? error.message : String(error);
    throw error;
  }
  const headers = answerHeaders(response.headers);
  exchange.answer = { status: response.status, headers };
  const reading = response.clone().text().then(
    (text) => Object.assign(exchange.answer, readable(text, headers['content-type'])),
    (error) => Object.assign(exchange.answer, { cut: error.message }));
  call.pending.push(reading);
  return response;
}

// Calls of the old code through the global fetch, whoever replaced it in the test.
const realFetch = globalThis.fetch;
globalThis.fetch = function fetchOfThisProcess(input, init) {
  const current = store.getStore();
  if (current?.call && !current.inFetch) return recordFetch(current.call, realFetch, input, init);
  return realFetch(input, init);
};
globalThis.__g22Fetch = function fetchOfOldCode(input, init) {
  const current = store.getStore();
  const target = globalThis.fetch;
  if (!current?.call) return target(input, init);
  return store.run({ ...current, inFetch: true }, () => recordFetch(current.call, target, input, init));
};

// A page reader the test hands to the audit: `(url, domain, options) => { status, body, headers }`.
function recordedReader(reader) {
  if (typeof reader !== 'function') return reader;
  return async function readerOfTest(url, domain, options) {
    const call = store.getStore()?.call;
    const exchange = { request: { url: String(url?.href ?? url), domain, options: plain(options) } };
    call?.exchanges.push(exchange);
    try {
      const page = await reader(url, domain, options);
      const given = page?.headers instanceof Headers ? [...page.headers] : Object.entries(plain(page?.headers) ?? {});
      const headers = page?.headers === undefined ? undefined : answerHeaders(given);
      exchange.answer = { status: page?.status, headers, text: page?.body ?? null };
      return page;
    } catch (error) {
      exchange.failure = error instanceof Error ? error.message : String(error);
      throw error;
    }
  };
}

function withRecordedReader(values, readerAt) {
  if (readerAt === undefined) return values;
  const copy = [...values];
  if (readerAt === 'options') copy[2] = copy[2] && { ...copy[2], fetchResource: recordedReader(copy[2].fetchResource) };
  else copy[readerAt] = recordedReader(copy[readerAt]);
  return copy;
}

globalThis.__g22Wrap = function wrap(name, original, readerAt) {
  return function recorded(...values) {
    const current = store.getStore();
    if (!current?.test || current.call) return original.apply(this, values);
    const call = { fn: name, input: plain(values), exchanges: [], pending: [], settings: keySettings() };
    current.test.calls.push(call);
    const passed = withRecordedReader(values, readerAt);
    const refused = (error) => {
      call.error = error instanceof Error ? error.message : String(error);
      if (error instanceof Error && error.constructor !== Error) call.type = error.constructor.name;
      // The HTTP status a refusal carries, and whether the old code would try the step again.
      for (const member of ['status', 'retry']) {
        const value = error?.[member];
        if (typeof value === 'number' || typeof value === 'boolean') call[member] = value;
      }
    };
    // A function that answers at once keeps doing so: the old tests call the plan without waiting.
    return store.run({ ...current, call }, () => {
      let output;
      try {
        output = original.apply(this, passed);
      } catch (error) {
        refused(error);
        throw error;
      }
      if (typeof output?.then !== 'function') {
        call.output = plain(output);
        return output;
      }
      const settled = () => Promise.all(call.pending);
      return output.then(async (value) => {
        await settled();
        call.output = plain(value);
        return value;
      }, async (error) => {
        await settled();
        refused(error);
        throw error;
      });
    });
  };
};

// The settings a supplier key can stand in, with their values at the time of the call, so they can be marked.
function keySettings() {
  const names = Object.keys(process.env).filter((name) => /KEY|TOKEN|SECRET|PASSWORD|LOGIN|_URL|ORIGIN|MODEL|CONNECTIONS/.test(name));
  return Object.fromEntries(names.filter((name) => process.env[name]).sort().map((name) => [name, process.env[name]]));
}

// The line of the old test file that declared a case: for a case a loop makes, the line inside the loop.
function declaredAt() {
  const frames = new Error().stack.split('\n');
  const inTest = frames.find((frame) => /\.test\.mjs:\d+:\d+\)?$/.test(frame) && !frame.includes('record-hooks'));
  const line = inTest?.match(/:(\d+):\d+\)?$/)?.[1];
  return line === undefined ? undefined : Number(line);
}

function recordedBody(names, body, line) {
  if (typeof body !== 'function') return body;
  return async function recordedTest(context, ...rest) {
    const entry = { name: names, line, calls: [], passed: false };
    tests.push(entry);
    const proxy = contextOf(context, names);
    await store.run({ test: entry }, async () => {
      await body(proxy, ...rest);
      entry.passed = true;
    });
  };
}

// The test context, with `t.test` recording its sub-tests under their full name.
function contextOf(context, names) {
  return new Proxy(context, {
    get(target, member) {
      if (member === 'test') {
        return (name, options, body) => {
          const [chosen, run] = typeof options === 'function' ? [{}, options] : [options ?? {}, body];
          return target.test(name, chosen, recordedBody([...names, name], run, declaredAt()));
        };
      }
      const value = Reflect.get(target, member);
      return typeof value === 'function' ? value.bind(target) : value;
    },
  });
}

globalThis.__g22Test = function wrapTest(real) {
  function test(name, options, body) {
    const [chosen, run] = typeof options === 'function' ? [{}, options] : [options ?? {}, body];
    return real(name, chosen, recordedBody([name], run, declaredAt()));
  }
  return Object.assign(test, { skip: real.skip, todo: real.todo, only: real.only });
};

const testModule = [
  "import * as real from 'node:test';",
  'export const test = globalThis.__g22Test(real.test);',
  'export const it = test;',
  'export default test;',
  'export const { after, afterEach, before, beforeEach, describe, mock, run, suite } = real;',
].join('\n');

function wrappers(path) {
  const end = Object.keys(entryPoints).find((name) => path.endsWith('/' + name));
  if (!end) return '';
  return entryPoints[end].map(([name, readerAt]) => {
    const at = readerAt === undefined ? 'undefined' : JSON.stringify(readerAt);
    return name + ' = globalThis.__g22Wrap(' + JSON.stringify(name) + ', ' + name + ', ' + at + ');';
  }).join('\n');
}

registerHooks({
  resolve(specifier, context, next) {
    const isOldTest = fromOldTest.test(context.parentURL ?? '');
    if (isOldTest && specifier === 'node:test') {
      return { url: 'data:text/javascript,' + encodeURIComponent(testModule), shortCircuit: true };
    }
    return next(specifier, context);
  },
  load(url, context, next) {
    const loaded = next(url, context);
    const isRecorded = url.startsWith('file:') && recordedCode.some((folder) => url.includes(folder));
    if (!isRecorded) return loaded;
    const path = new URL(url).pathname;
    let source = String(loaded.source);
    if (!importsFetch.test(source)) source = 'const fetch = (...values) => globalThis.__g22Fetch(...values);\n' + source;
    return { ...loaded, source: source + '\n' + wrappers(path) + '\n' };
  },
});

const secretSetting = /KEY|TOKEN|SECRET|PASSWORD|LOGIN/;
const secretMember = /token|secret|password|key/i;
// Saved credential members that hold a secret; a domain, a site, a property or a model name stays as it is.
const secretCredential = /token|secret|password|key|login/i;

// A setting that holds JSON, such as the Google map of the operator: the token members inside it are keys too.
function visitSetting(name, text, add) {
  let parsed;
  try {
    parsed = JSON.parse(text);
  } catch {
    return;
  }
  const visit = (value, path) => {
    if (value === null || typeof value !== 'object') return;
    for (const [member, inner] of Object.entries(value)) {
      if (secretMember.test(member) && typeof inner === 'string') add(inner, 'setting ' + name + ' ' + path + member);
      else visit(inner, path + member + '.');
    }
  };
  visit(parsed, '');
}

// The saved credentials of a call and the key settings of the process. Each value becomes a numbered mark; `keys`
// says which credential fields and settings held it.
function secretsOf(call) {
  const holders = new Map();
  const add = (secret, holder) => {
    if (typeof secret !== 'string' || secret.length < 3) return;
    if (!holders.has(secret)) holders.set(secret, []);
    holders.get(secret).push(holder);
  };
  const visit = (value) => {
    if (value === null || typeof value !== 'object') return;
    if (value.credentials && typeof value.credentials === 'object') {
      for (const [name, secret] of Object.entries(value.credentials)) {
        if (secretCredential.test(name)) add(secret, 'credential ' + name);
      }
    }
    for (const member of Object.values(value)) visit(member);
  };
  visit(call.input);
  for (const [name, secret] of Object.entries(call.settings)) {
    if (secretSetting.test(name)) add(secret, 'setting ' + name);
    else visitSetting(name, secret, add);
  }
  const marks = [...holders].map(([secret, names], at) => [secret, '<key:' + (at + 1) + '>', names]);
  call.keys = Object.fromEntries(marks.map(([, mark, names]) => [mark, names]));
  return marks.map(([secret, mark]) => [secret, mark]).sort(([left], [right]) => right.length - left.length);
}

function replaced(text, secrets) {
  let result = text;
  for (const [secret, mark] of secrets) result = result.replaceAll(secret, mark);
  const basic = /^Basic ([A-Za-z0-9+/=]+)$/.exec(result);
  if (!basic) return result;
  const decoded = Buffer.from(basic[1], 'base64').toString('utf8');
  const markedDecoded = replaced(decoded, secrets);
  return markedDecoded === decoded ? result : 'Basic base64(' + markedDecoded + ')';
}

function withMarks(value, secrets) {
  if (typeof value === 'string') return replaced(value, secrets);
  if (value === null || typeof value !== 'object') return value;
  if (Array.isArray(value)) return value.map((member) => withMarks(member, secrets));
  return Object.fromEntries(Object.entries(value).map(([name, member]) => [replaced(name, secrets), withMarks(member, secrets)]));
}

process.on('exit', () => {
  const written = tests.map(({ name, line, calls, passed }) => ({
    name, line, passed, calls: calls.map(({ pending: _, ...call }) => {
      const secrets = secretsOf(call);
      return withMarks(call, secrets);
    }),
  }));
  writeFileSync(recordFile, JSON.stringify(written));
});
