// SPDX-License-Identifier: Apache-2.0
// What the old web server decided around a call of a screen: which operations a browser session reached and with
// which query keys, the paths of its own test, the same-origin rule, the body read up to a limit, the legal links, the
// CSV text and the label of a workspace.
import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { registerHooks } from 'node:module';
import { extname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const sessionFile = 'apps/web/src/lib/server-session.mjs';
const sessionTest = 'apps/web/tests/session.test.mjs';
const methods = ['get', 'post', 'put', 'patch', 'delete'];

// A value of each path parameter that fits its schema, so the rule of the old relay is asked about a real address.
const uuid = '0b5d9a4e-2f53-4d7b-9a51-3c8f7e2d1a60';
const byPattern = {
  '^[0-9a-f]{64}$': 'a'.repeat(64),
  '^[a-z][a-z0-9-]{0,63}$': 'starter-pack',
  '^[A-Za-z0-9-]{16,64}$': 'person-0000000001',
  '^plb_[A-Za-z0-9_-]{22}$': 'plb_' + 'A'.repeat(22),
};

function valueOf({ schema = {} }) {
  if (schema.format === 'uuid') return uuid;
  if (schema.pattern) return byPattern[schema.pattern];
  if (schema.type === 'integer') return String(schema.minimum ?? 0);
  return 'example';
}

function resolved(document, part) {
  if (!part.$ref) return part;
  const keys = part.$ref.split('/').slice(1);
  return keys.reduce((found, key) => found[key], document);
}

function operationsOf(document) {
  const resolve = (part) => resolved(document, part);
  const operations = [];
  for (const [path, item] of Object.entries(document.paths)) {
    for (const method of methods.filter((name) => item[name])) {
      const operation = item[method];
      const parameters = [...(item.parameters ?? []), ...(operation.parameters ?? [])].map(resolve);
      const inPath = new Map(parameters.filter((part) => part.in === 'path').map((part) => [part.name, valueOf(part)]));
      const address = path.replace(/^\/v1\//, '').replace(/\{(\w+)\}/g, (_, name) => inPath.get(name));
      const query = parameters.filter((part) => part.in === 'query').map(({ name }) => name);
      operations.push({ operationId: operation.operationId, method: method.toUpperCase(), path, segments: address.split('/'), query });
    }
  }
  return operations;
}

// Runs the old test of the relay rules and writes down every question it asked them, with the answer.
function recordingHooks(oldCode) {
  const real = pathToFileURL(join(oldCode, sessionFile)).href;
  const recorder = [
    `import * as real from ${JSON.stringify(real)};`,
    'const calls = { push: (call) => globalThis.webGoldenCalls.push(call) };',
    'const settings = () => ({ NODE_ENV: process.env.NODE_ENV ?? null, PINLER_PUBLIC_URL: process.env.PINLER_PUBLIC_URL ?? null });',
    'export const { lifetimeSeconds, seal, unseal } = real;',
    'export function approvedPath(...input) { const output = real.approvedPath(...input); calls.push({ name: "approvedPath", input, output }); return output; }',
    'export function forwardedQueryKeys(...input) { const output = real.forwardedQueryKeys(...input); calls.push({ name: "forwardedQueryKeys", input, output }); return output; }',
    'export function sameOrigin(request) { const output = real.sameOrigin(request); calls.push({ name: "sameOrigin", input: [request.url, request.headers.get("origin"), settings().PINLER_PUBLIC_URL], output }); return output; }',
    'export function secureCookie(url) { const output = real.secureCookie(url); calls.push({ name: "secureCookie", input: [url, settings()], output }); return output; }',
  ].join('\n');
  const collector = 'export function test(name, run) { globalThis.webGoldenTests.push({ name, run }); }\nexport default test;\n';
  const asModule = (source) => 'data:text/javascript,' + encodeURIComponent(source);
  registerHooks({
    resolve(specifier, context, next) {
      const fromRecordedTest = context.parentURL?.endsWith('?recorded');
      if (fromRecordedTest && specifier === 'node:test') return { url: asModule(collector), shortCircuit: true };
      if (fromRecordedTest && specifier.endsWith('server-session.mjs')) return { url: asModule(recorder), shortCircuit: true };
      return next(specifier, context);
    },
  });
}

// The old tests expect a shell without these settings, as their own runner had.
const sessionTestSettings = { NODE_ENV: undefined, PINLER_PUBLIC_URL: undefined };

async function testedPaths(oldCode) {
  globalThis.webGoldenCalls = [];
  globalThis.webGoldenTests = [];
  recordingHooks(oldCode);
  await import(pathToFileURL(join(oldCode, sessionTest)).href + '?recorded');
  const savedSettings = settingsNow(Object.keys(sessionTestSettings));
  applySettings(sessionTestSettings);
  const tests = [];
  try {
    for (const { name, run } of globalThis.webGoldenTests) {
      globalThis.webGoldenCalls = [];
      await run();
      tests.push({ name, calls: globalThis.webGoldenCalls });
    }
  } finally {
    applySettings(savedSettings);
  }
  return tests;
}

function testLines(test) {
  const calls = test.calls.map((call) => JSON.stringify(call));
  return JSON.stringify(test.name) + ': [\n' + calls.join(',\n') + '\n]';
}

function applySettings(values) {
  for (const [name, value] of Object.entries(values)) {
    if (value === undefined) delete process.env[name];
    else process.env[name] = value;
  }
}

function settingsNow(names) {
  return Object.fromEntries(names.map((name) => [name, process.env[name]]));
}

function withSettings(settings, act) {
  const saved = settingsNow(['NODE_ENV', 'PINLER_PUBLIC_URL']);
  applySettings(settings);
  try {
    return act();
  } finally {
    applySettings(saved);
  }
}

/** A body that arrives in pieces, cut at the given byte offsets. */
function bodyOf(text, cuts) {
  if (text === null) return null;
  const bytes = new TextEncoder().encode(text);
  const ends = [...cuts, bytes.byteLength];
  return new ReadableStream({
    start(controller) {
      ends.reduce((start, end) => {
        controller.enqueue(bytes.slice(start, end));
        return end;
      }, 0);
      controller.close();
    },
  });
}

const origins = [
  ['http://localhost:4311/api/session', 'http://localhost:4311', undefined],
  ['http://localhost:4311/api/session', 'https://other.example', undefined],
  ['http://localhost:4311/api/session', null, undefined],
  ['http://localhost:4311/api/session', '', undefined],
  ['http://localhost:4311/api/session', 'null', undefined],
  ['http://localhost:4311/api/session', 'http://localhost:4312', undefined],
  ['http://localhost:4311/api/session', 'https://localhost:4311', undefined],
  ['http://localhost:4311/api/session', 'http://127.0.0.1:4311', undefined],
  ['http://localhost:4311/api/session', 'http://LOCALHOST:4311', undefined],
  ['http://localhost:4311/api/session', 'http://localhost:4311/', undefined],
  ['http://localhost:80/api/session', 'http://localhost', undefined],
  ['http://127.0.0.1:3000/api/research/projects', 'https://app.example.test', 'https://app.example.test'],
  ['http://127.0.0.1:3000/api/research/projects', 'http://127.0.0.1:3000', 'https://app.example.test'],
  ['http://127.0.0.1:3000/api/research/projects', 'https://app.example.test', 'https://app.example.test/'],
  ['http://127.0.0.1:3000/api/research/projects', 'https://app.example.test', 'https://app.example.test/pinler'],
  ['http://127.0.0.1:3000/api/research/projects', 'https://app.example.test:443', 'https://app.example.test'],
  ['http://127.0.0.1:3000/api/research/projects', 'https://app.example.test', 'not an address'],
  ['http://127.0.0.1:3000/api/research/projects', 'http://127.0.0.1:3000', ''],
];

const bodies = [
  ['Zoë', [3], 4], ['Zoë', [3], 3], [null, [], 4], ['', [], 4], ['', [], 0], ['a', [], 0], ['abcd', [], 4], ['abcde', [], 4],
  ['abcde', [1, 2, 3, 4], 5], ['abcde', [1, 2, 3, 4], 4], ['😀', [1, 2, 3], 4], ['😀', [1, 2, 3], 3], ['é😀é', [1, 3, 5], 8],
  ['é😀é', [1, 3, 5], 7], ['{"email":"ines@example.com"}', [10], 2048], ['x'.repeat(64), [32], 64], ['x'.repeat(65), [32], 64],
  ['日本語', [2, 4, 6, 8], 9],
];

const legalSettings = [
  {}, { PINLER_TERMS_URL: ' https://example.com/terms ', PINLER_PRIVACY_URL: 'https://example.com/privacy' },
  { PINLER_TERMS_URL: 'https://example.com/terms' }, { PINLER_PRIVACY_URL: 'http://example.com/privacy' },
  { PINLER_TERMS_URL: '' }, { PINLER_TERMS_URL: ' ' }, { PINLER_TERMS_URL: 'example.com/terms' },
  { PINLER_TERMS_URL: 'javascript:alert(1)' }, { PINLER_TERMS_URL: 'mailto:legal@example.com' }, { PINLER_TERMS_URL: 'ftp://example.com/terms' },
  { PINLER_TERMS_URL: 'HTTPS://EXAMPLE.COM/Terms' }, { PINLER_TERMS_URL: 'https://example.com/terms?lang=en#part-2' },
  { PINLER_TERMS_URL: 'https://example.com/ünder terms' }, { PINLER_TERMS_URL: 'https://' }, { PINLER_TERMS_URL: '\thttps://example.com/terms\n' },
];

const choice = { tenant: 'user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10', role: 'editor', ownerName: 'Marie Laurent', ownerEmail: 'marie@example.com' };
const labels = [
  [choice, true], [choice, false], [{ ...choice, ownerName: '  ' }, false], [{ ...choice, ownerName: null }, false],
  [{ ...choice, ownerName: ' Marie ' }, false], [{ ...choice, ownerName: '', ownerEmail: '' }, false],
  [{ tenant: 'acme-agency', role: 'viewer', ownerName: null, ownerEmail: null }, false],
  [{ tenant: 'acme-agency', role: 'viewer', ownerName: null, ownerEmail: null }, true],
];

const relayFile = 'apps/web/src/app/api/research/[...segments]/route.ts';
const relayFrom = [relayFile, 'apps/web/src/lib/api-server.ts', 'apps/web/src/lib/browser-auth.ts'];
// Next names a host of this computer `localhost`, whatever the browser asked for, and the rule of the same site reads that name.
const webAddress = 'http://localhost:4311';
const apiAddress = 'http://api.example.test/v1';
const accessKey = 'made-up-access-key';
const members = ['workspace', 'members'];
const invitations = ['workspace', 'invitations'];
const invitation = '{"email":"ines@example.com","role":"editor"}';
// Without a public address the relay compares the origin with the address the request came to.
const relaySettings = {
  PINLER_WEB_SESSION_SECRET: 'a made-up secret of the recorded answers, used nowhere else',
  PINLER_API_URL: apiAddress,
  PINLER_PUBLIC_URL: undefined,
};

// The old route names its neighbours without an extension and `next/server` by a path Node does not complete itself.
function completingHooks(oldCode) {
  const oldRoot = pathToFileURL(oldCode).href;
  registerHooks({
    resolve(specifier, context, next) {
      const isFromOldCode = context.parentURL?.startsWith(oldRoot) ?? false;
      if (!isFromOldCode) return next(specifier, context);
      if (specifier === 'next/server') return next('next/server.js', context);
      const isBareRelative = specifier.startsWith('.') && extname(specifier) === '';
      if (!isBareRelative) return next(specifier, context);
      const found = ['.ts', '.tsx', '.mjs'].map((ending) => new URL(specifier + ending, context.parentURL));
      const file = found.find((url) => existsSync(fileURLToPath(url)));
      return next(file?.href ?? specifier, context);
    },
  });
}

// What the made-up API answers. `null` stands for an API that cannot be reached.
const json = (status, body) => ({ status, type: 'application/json', body: JSON.stringify(body) });
const fine = json(200, { items: [] });

const created = json(201, { id: 'invitation-1' });
const otherSite = 'https://other.example';
const read = (name, more = {}) => ({ name, method: 'GET', segments: members, session: 'access key', api: fine, ...more });
const write = (name, more = {}) => ({
  name,
  method: 'POST',
  segments: invitations,
  origin: webAddress,
  session: 'access key',
  body: invitation,
  api: created,
  ...more,
});

// Each case: what the browser sends, and what the API answers if the relay asks it.
const relayCases = [
  read('an unknown operation', { segments: ['projects', 'nothing-here'] }),
  write('a write from another site', { origin: otherSite }),
  write('a write without an origin', { origin: undefined }),
  read('a read without a session', { session: 'none' }),
  read('a read with a session cookie that does not open', { session: 'broken' }),
  write('an unknown write from another site without a session', { segments: ['nothing-here'], origin: otherSite, session: 'none' }),
  write('a known write from another site without a session', { origin: otherSite, session: 'none' }),
  read('a read from another site', { origin: otherSite }),
  write('a write of the same site'),
  write('a write from 127.0.0.1, which Next calls localhost', { origin: 'http://127.0.0.1:4311', address: 'http://127.0.0.1:4311' }),
  write('a request key that fits', { key: 'invite-0001' }),
  write('a request key with a sign the API does not take', { key: 'invite_0001' }),
  write('a request key of 100 signs', { key: 'k'.repeat(100) }),
  write('a request key of 101 signs', { key: 'k'.repeat(101) }),
  write('an empty request key', { key: '' }),
  read('the query keys of a read, and one it does not have', { query: 'days=7&unknown=1&limit=5&offset=10&series=daily' }),
  read('a query key given twice', { query: 'limit=5&limit=50' }),
  read('a query key without a value', { query: 'limit=&offset' }),
  write('a write takes no query key', { query: 'limit=5' }),
  read('a refusal of the API keeps its status and text', { api: json(404, { message: 'Project not found.' }) }),
  write('a refusal of the API with its fields', {
    api: json(422, { message: 'Check the fields.', errors: [{ field: 'email', message: 'Enter an email address.' }] }),
  }),
  read('an API that answers JSON with a character set', { api: { status: 200, type: 'application/json; charset=utf-8', body: '[]' } }),
  read('an API that answers a page', { api: { status: 500, type: 'text/html', body: '<p>Internal error</p>' } }),
  read('an API that answers without a type', { api: { status: 204, type: null, body: '' } }),
  read('an API that cannot be reached', { api: null }),
  read('an account session in a workspace', { session: 'account', workspace: 'acme-agency' }),
  read('an account session with a workspace name that does not fit', { session: 'account', workspace: 'Acme Agency' }),
  read('an account session behind HTTPS', { session: 'secure account' }),
];

function cookieOf(session, sealed, workspace) {
  const cookies = [];
  if (session === 'access key') cookies.push('pinler_session=' + sealed);
  if (session === 'broken') cookies.push('pinler_session=not-a-sealed-session');
  if (session === 'account') cookies.push('pinler-id.session_token=made-up-session');
  if (session === 'secure account') cookies.push('__Secure-pinler-id.session_token=made-up-session');
  if (workspace !== undefined) cookies.push('pinler_workspace=' + encodeURIComponent(workspace));
  return cookies.join('; ');
}

function requestOf(NextRequest, relayCase, sealed) {
  const { method, segments, query, origin, session, workspace, key, body, address: site = webAddress } = relayCase;
  const headers = new Headers({ cookie: cookieOf(session, sealed, workspace) });
  if (origin !== undefined) headers.set('origin', origin);
  if (key !== undefined) headers.set('idempotency-key', key);
  let address = site + '/api/research/' + segments.join('/');
  if (query !== undefined) address += '?' + query;
  return new NextRequest(address, { method, headers, body });
}

// The made-up API: it keeps what the relay sent and answers what the case says.
function apiOf(answer, sent) {
  return async (address, init) => {
    sent.push({ address: String(address), method: init.method, headers: init.headers, body: init.body ?? null });
    if (answer === null) throw new TypeError('fetch failed');
    const headers = {};
    if (answer.type !== null) headers['content-type'] = answer.type;
    return new Response(answer.body || null, { status: answer.status, headers });
  };
}

async function answerOfRelay(handler, request, segments, answer) {
  const sent = [];
  globalThis.fetch = apiOf(answer, sent);
  const response = await handler(request, { params: Promise.resolve({ segments }) });
  const headers = { 'content-type': response.headers.get('content-type'), 'cache-control': response.headers.get('cache-control') };
  return { sent, answer: { status: response.status, headers, body: await response.text() } };
}

/** The old relay of the screens, run on made-up requests against a made-up API. */
async function relayAnswers(oldPath, oldPackage) {
  completingHooks(oldPath(''));
  const savedSettings = settingsNow(Object.keys(relaySettings));
  const savedFetch = globalThis.fetch;
  applySettings(relaySettings);
  try {
    const route = await import(pathToFileURL(oldPath(relayFile)).href);
    const { seal } = await import(pathToFileURL(oldPath(sessionFile)).href);
    const { NextRequest } = oldPackage('apps/web', 'next/server');
    const lines = [];
    for (const relayCase of relayCases) {
      const request = requestOf(NextRequest, relayCase, seal(accessKey));
      const recorded = await answerOfRelay(route[relayCase.method], request, relayCase.segments, relayCase.api);
      lines.push(JSON.stringify({ ...relayCase, ...recorded }));
    }
    return '{\n"from": ' + JSON.stringify(relayFrom) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n';
  } finally {
    applySettings(savedSettings);
    globalThis.fetch = savedFetch;
  }
}

export default async function generate({ old, oldPath, oldPackage, file, cases }) {
  const { approvedPath, forwardedQueryKeys, sameOrigin } = await old(sessionFile);
  const document = oldPackage('apps/api', 'yaml').parse(await readFile(oldPath('apps/api/openapi.yaml'), 'utf8'));
  const operations = operationsOf(document).map(({ method, segments, query, ...operation }) => {
    const approved = approvedPath(method, segments);
    let queryKeys = [];
    if (approved) queryKeys = forwardedQueryKeys(method, segments);
    return JSON.stringify({ ...operation, method, segments, approved, query, queryKeys });
  });
  const from = JSON.stringify(['apps/api/openapi.yaml', sessionFile]);
  file('operations.json', '{\n"from": ' + from + ',\n"operations": [\n' + operations.join(',\n') + '\n]\n}\n');

  const tests = (await testedPaths(oldPath(''))).map(testLines);
  file('session-test.json', '{\n"from": ' + JSON.stringify([sessionTest]) + ',\n"tests": {\n' + tests.join(',\n') + '\n}\n}\n');

  const sameOriginOf = (address, origin, publicAddress) => {
    const headers = {};
    if (origin !== null) headers.origin = origin;
    return withSettings({ PINLER_PUBLIC_URL: publicAddress }, () => sameOrigin(new Request(address, { headers })));
  };
  await cases('same-origin', [sessionFile], sameOriginOf, origins);

  const { readBoundedText } = await old('apps/web/src/lib/bounded-body.mjs');
  await cases('bounded-body', ['apps/web/src/lib/bounded-body.mjs'], (text, cuts, limit) => readBoundedText(bodyOf(text, cuts), limit), bodies);

  const { legalPages } = await old('apps/web/src/lib/legal-pages.ts');
  await cases('legal-pages', ['apps/web/src/lib/legal-pages.ts'], legalPages, legalSettings.map((settings) => [settings]));

  const { toCsv } = await old('apps/web/src/lib/export.ts');
  const { goldenRows } = await import('../../../packages/kit/ui/src/export/table.golden.ts');
  await cases('csv', ['apps/web/src/lib/export.ts'], toCsv, [[goldenRows], [[]], [[[]]], [[['']]], [[[null, undefined, 0, -1.5]]]]);

  const { workspaceLabel } = await old('apps/web/src/lib/workspaces.ts');
  await cases('workspace-labels', ['apps/web/src/lib/workspaces.ts'], workspaceLabel, labels);

  file('relay.json', await relayAnswers(oldPath, oldPackage));
}
