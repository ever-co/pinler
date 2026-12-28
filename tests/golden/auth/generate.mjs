// SPDX-License-Identifier: Apache-2.0
// What the old guard answered: which credential opens which route, every refusal with its status and its body, and what
// the guard left on the request for the handler. The old guard (`apps/api/src/access.ts`), its session lookup and its key
// lookup run in this process over an in-memory database, in front of made-up routes that carry the five marks, and are
// asked over plain HTTP so the old server reads the headers itself. The start checks build the whole old module with
// the settings of each case.
import { connect } from 'node:net';

const authUrl = 'http://localhost:14421';
const authSecret = 'made-up-signing-secret-of-the-golden-files';
const demoSecret = 'made-up-demo-secret-of-the-golden-files-0';
const operatorKeys = {
  acme: 'acme-operator-key-made-up-for-golden-files',
  globex: 'globex-operator-key-made-up-for-golden-file',
  shortest: '!' + 'b'.repeat(30) + '~',
  longest: 'L' + 'c'.repeat(510) + 'L',
};
const unknownKey = 'pnl_' + 'Q'.repeat(43);
const junk = (length) => 'z'.repeat(length);
const accounts = ['owner', 'editor', 'viewer', 'co-owner', 'outsider', 'bound', 'unverified', 'signed-out', 'ended'];
const visitors = ['visitor', 'visitor-ended'];
const markNames = ['IntegrationAccess', 'AccountRequired', 'OpenToViewers', 'OwnersOnly', 'DemoUnavailable'];
const requestMethods = ['GET', 'POST', 'PUT', 'DELETE', 'PATCH', 'ALL', 'OPTIONS', 'HEAD'];

// Every value that changes from run to run or opens something, and the mark that stands for it in the files.
function markBook() {
  const marks = new Map();
  return {
    add(value, mark) {
      if (value.length < 8) throw new Error('A mark needs a longer value than ' + JSON.stringify(value));
      marks.set(value, mark);
    },
    hide(text) {
      const values = [...marks.keys()].sort((a, b) => b.length - a.length);
      return values.reduce((hidden, value) => hidden.replaceAll(value, marks.get(value)), text);
    },
  };
}

function assertNothingChanges(text) {
  const changing = [/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i, /pnl_[A-Za-z0-9_-]{43}/, /192\.0\.2\./,
    /PinlerSession (?![<z])/i, /127\.0\.0\.1:(?!3000)\d/];
  const found = changing.find((pattern) => pattern.test(text.replaceAll(unknownKey, '')));
  if (found) throw new Error('A value that changes from run to run was left without a mark: ' + text.match(found)[0]);
}

// The settings of one case, and nothing else of the settings of this process.
async function withSettings(settings, act) {
  const kept = { ...process.env };
  for (const name of Object.keys(process.env)) {
    if (name.startsWith('PINLER_') || name === 'DATABASE_URL') delete process.env[name];
  }
  Object.assign(process.env, { NODE_ENV: 'test' }, settings);
  try {
    return await act();
  } finally {
    for (const name of Object.keys(process.env)) delete process.env[name];
    Object.assign(process.env, kept);
  }
}

function dechunk(bytes) {
  const parts = [];
  let at = 0;
  for (;;) {
    const end = bytes.indexOf('\r\n', at);
    const size = Number.parseInt(bytes.subarray(at, end).toString('latin1'), 16);
    if (!size) return Buffer.concat(parts);
    parts.push(bytes.subarray(end + 2, end + 2 + size));
    at = end + 4 + size;
  }
}

function answerOf(raw, method) {
  const split = raw.indexOf('\r\n\r\n');
  const head = raw.subarray(0, split).toString('latin1').split('\r\n');
  const status = Number(head[0].split(' ')[1]);
  const headers = Object.fromEntries(head.slice(1).map((line) => {
    const colon = line.indexOf(':');
    return [line.slice(0, colon).toLowerCase(), line.slice(colon + 1).trim()];
  }));
  const rest = raw.subarray(split + 4);
  const bytes = headers['transfer-encoding'] === 'chunked' ? dechunk(rest) : rest;
  const text = bytes.toString('utf8');
  if (method === 'HEAD' || !text) return { status, body: null };
  const isJson = (headers['content-type'] ?? '').includes('json');
  return { status, body: isJson ? JSON.parse(text) : text };
}

// One request with exactly these header lines, so the old server parses repeated and odd headers itself.
function ask(port, method, path, headers) {
  const lines = [method + ' ' + path + ' HTTP/1.1', 'Host: 127.0.0.1:' + port, 'Connection: close'];
  for (const [name, value] of headers) lines.push(name + ': ' + value);
  if (['POST', 'PUT', 'PATCH'].includes(method)) lines.push('Content-Length: 0');
  return new Promise((resolve, reject) => {
    const socket = connect(port, '127.0.0.1');
    const chunks = [];
    socket.on('data', (chunk) => chunks.push(chunk));
    socket.on('error', reject);
    socket.on('end', () => resolve(answerOf(Buffer.concat(chunks), method)));
    socket.write(Buffer.from(lines.join('\r\n') + '\r\n\r\n', 'utf8'));
  });
}

async function oldParts({ old, oldPackage }) {
  oldPackage('apps/api', 'reflect-metadata');
  const common = oldPackage('apps/api', '@nestjs/common');
  const core = oldPackage('apps/api', '@nestjs/core');
  return {
    common, core,
    access: await old('apps/api/dist/access.js'),
    demo: await old('apps/api/dist/demo.js'),
    browser: await old('apps/api/dist/browser-auth.js'),
    keys: await old('apps/api/dist/integration-keys.js'),
    members: await old('apps/api/dist/workspace-members.js'),
    database: await old('apps/api/dist/database.js'),
    schema: await old('apps/api/dist/auth-schema.js'),
    tools: await old('apps/api/dist/public-tools.controller.js'),
    limits: await old('apps/api/dist/public-tools-limits.js'),
    app: await old('apps/api/dist/app.js'),
    anonymous: await old('apps/api/dist/anonymous-workspaces.js'),
    webSession: await old('apps/web/src/lib/server-session.mjs'),
    fixture: await old('apps/api/test/fixtures/account-identity.mjs'),
  };
}

// The made-up routes. Each one answers with what the guard put on the request, so a case keeps it.
function probeControllers(parts, seen, realRoutes) {
  const { common, access, demo, tools } = parts;
  const route = (Controller, name, marks = {}, mapping = common.All) => {
    const handler = { [name](request) {
      seen.put = Object.fromEntries(['tenant', 'integrationScope', 'person', 'visitor', 'publicCaller']
        .filter((field) => request[field] !== undefined).map((field) => [field, request[field]]));
      return {};
    } }[name];
    Controller.prototype[name] = handler;
    const descriptor = Object.getOwnPropertyDescriptor(Controller.prototype, name);
    mapping(name)(Controller.prototype, name, descriptor);
    common.HttpCode(200)(Controller.prototype, name, descriptor);
    common.Req()(Controller.prototype, name, 0);
    for (const [mark, value] of Object.entries(marks)) access[mark] ? access[mark](value)(Controller.prototype, name, descriptor)
      : demo[mark](value)(Controller.prototype, name, descriptor);
  };
  const controller = (path, guard, groupMarks = {}) => {
    const Controller = { [path]: class {} }[path];
    common.Controller(path)(Controller);
    common.UseGuards(guard)(Controller);
    for (const [mark, value] of Object.entries(groupMarks)) (access[mark] ?? demo[mark])(value)(Controller);
    return Controller;
  };
  const sentences = demo.demoMessages;
  const Probe = controller('probe', access.TenantGuard);
  route(Probe, 'plain');
  route(Probe, 'read', { IntegrationAccess: 'read' });
  route(Probe, 'research', { IntegrationAccess: 'research' });
  route(Probe, 'account', { AccountRequired: 'invite people' });
  route(Probe, 'viewers', { OpenToViewers: true });
  route(Probe, 'owners', { OwnersOnly: true });
  route(Probe, 'owners-viewers', { OwnersOnly: true, OpenToViewers: true });
  route(Probe, 'owners-account', { OwnersOnly: true, AccountRequired: 'connect a provider' });
  route(Probe, 'read-owners', { IntegrationAccess: 'read', OwnersOnly: true });
  route(Probe, 'read-account', { IntegrationAccess: 'read', AccountRequired: 'share the results report' });
  route(Probe, 'demo', { DemoUnavailable: sentences.accounts });
  route(Probe, 'demo-account', { DemoUnavailable: sentences.accounts, AccountRequired: 'connect a provider' });
  const AccountGroup = controller('account-group', access.TenantGuard, { AccountRequired: 'join a workspace' });
  route(AccountGroup, 'inherits');
  route(AccountGroup, 'own', { AccountRequired: 'invite people' });
  route(AccountGroup, 'read', { IntegrationAccess: 'read' });
  const DemoGroup = controller('demo-group', access.TenantGuard, { DemoUnavailable: sentences.outside });
  route(DemoGroup, 'inherits');
  route(DemoGroup, 'own', { DemoUnavailable: sentences.writing });
  const Free = controller('free', tools.PublicToolCaller, { DemoUnavailable: sentences.tools });
  route(Free, 'read', { IntegrationAccess: 'read' });
  route(Free, 'viewers', { IntegrationAccess: 'read', OpenToViewers: true });
  route(Free, 'plain');
  const Real = controller('real', access.TenantGuard);
  const RealFree = controller('real-free', tools.PublicToolCaller);
  for (const real of realRoutes) route(real.free ? RealFree : Real, real.slug, real.marks);
  return [Probe, AccountGroup, DemoGroup, Free, Real, RealFree];
}

// The old operations by method and path, with their handler and their class.
function oldOperations({ app }) {
  const operations = new Map();
  for (const Controller of Reflect.getMetadata('controllers', app.AppModule)) {
    const base = [Reflect.getMetadata('path', Controller)].flat().filter(Boolean)[0] ?? '';
    for (const name of Object.getOwnPropertyNames(Controller.prototype)) {
      const handler = Object.getOwnPropertyDescriptor(Controller.prototype, name).value;
      const path = typeof handler === 'function' ? Reflect.getMetadata('path', handler) : undefined;
      if (path === undefined) continue;
      const method = requestMethods[Reflect.getMetadata('method', handler)];
      for (const one of [path].flat()) {
        const full = [base, one].join('/').split('/').filter(Boolean).join('/');
        operations.set(method + ' /' + full, { Controller, handler });
      }
    }
  }
  return operations;
}

// The marks of a real old operation, placed so the old guard reads them as it read them on the real route.
function slugOf(operation) {
  return operation.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/-$/, '');
}

function realRoute(parts, operations, name) {
  const found = operations.get(name);
  if (!found) {
    const near = [...operations.keys()].filter((one) => one.split('/')[2] === name.split('/')[2]);
    throw new Error('No old operation ' + name + '; near it: ' + near.join(', '));
  }
  const { Controller, handler } = found;
  const marks = {};
  for (const mark of markNames) {
    const decorator = parts.access[mark] ?? parts.demo[mark];
    const own = Reflect.getMetadata(decorator.KEY, handler);
    const readsGroup = mark === 'AccountRequired' || mark === 'DemoUnavailable';
    const value = own ?? (readsGroup ? Reflect.getMetadata(decorator.KEY, Controller) : undefined);
    if (value !== undefined) marks[mark] = value;
  }
  const guards = Reflect.getMetadata('__guards__', Controller) ?? [];
  const free = guards.includes(parts.tools.PublicToolCaller);
  return { name, slug: slugOf(name), marks, free, groupMarks: markNames.filter((mark) => {
    const decorator = parts.access[mark] ?? parts.demo[mark];
    return Reflect.getMetadata(decorator.KEY, handler) === undefined && marks[mark] !== undefined;
  }) };
}

// What the old guard reads on each route: the marks, and whether a mark sits on the route or on its group.
function describeRoutes(parts, controllers, realRoutes) {
  const reflector = new parts.core.Reflector();
  const routes = {};
  for (const Controller of controllers) {
    const base = Reflect.getMetadata('path', Controller);
    for (const name of Object.getOwnPropertyNames(Controller.prototype).filter((one) => one !== 'constructor')) {
      const handler = Controller.prototype[name];
      const where = (mark) => {
        const decorator = parts.access[mark] ?? parts.demo[mark];
        const real = realRoutes.find((one) => one.slug === name && base.startsWith('real'));
        if (real) return real.groupMarks.includes(mark) ? 'group' : 'route';
        return Reflect.getMetadata(decorator.KEY, handler) === undefined ? 'group' : 'route';
      };
      const overridden = (mark) => {
        const value = reflector.getAllAndOverride(parts.access[mark] ?? parts.demo[mark], [handler, Controller]);
        return value === undefined ? null : { value, on: where(mark) };
      };
      const guards = Reflect.getMetadata('__guards__', Controller);
      routes[base + '/' + name] = {
        guard: guards.includes(parts.tools.PublicToolCaller) ? 'free tools: credential optional' : 'credential required',
        integration_access: reflector.get(parts.access.IntegrationAccess, handler) ?? null,
        account_required: overridden('AccountRequired'),
        open_to_viewers: reflector.get(parts.access.OpenToViewers, handler) === true,
        owners_only: reflector.get(parts.access.OwnersOnly, handler) === true,
        demo_unavailable: overridden('DemoUnavailable'),
        ...(base.startsWith('real') ? { old_operation: realRoutes.find((one) => one.slug === name).name } : {}),
      };
    }
  }
  return routes;
}

function probeModule(parts, db, controllers) {
  const { common, core, access, demo, browser, keys, members, database, tools } = parts;
  const Probes = class {};
  common.Module({
    controllers,
    providers: [
      { provide: database.ResearchDatabase, useValue: { db } }, browser.BrowserAuth, keys.IntegrationKeys,
      members.WorkspaceMembers, demo.DemoMode, access.TenantGuard, tools.PublicToolCaller,
      { provide: core.APP_GUARD, useClass: demo.DemoGuard },
    ],
  })(Probes);
  return Probes;
}

async function startProbe(parts, db, controllers) {
  const app = await parts.core.NestFactory.create(probeModule(parts, db, controllers), { logger: false, abortOnError: false });
  await app.listen(0, '127.0.0.1');
  return { app, port: app.getHttpServer().address().port };
}

// People, keys and memberships, made through the old sign-in, the old key service and the old tables.
async function makeWorld(parts, app, storage, mailbox, book) {
  const browser = app.get(parts.browser.BrowserAuth);
  const keys = app.get(parts.keys.IntegrationKeys);
  const sql = (text, values) => storage.db.$client.query(text, values);
  let address = 0;
  const call = (path, init = {}) => {
    address += 1;
    const headers = { origin: authUrl, 'content-type': 'application/json', 'x-pinler-client-ip': '192.0.2.' + address, ...init.headers };
    return browser.identity.handler(new Request(authUrl + path, { redirect: 'manual', ...init, headers }));
  };
  const sessionOf = (answer) => {
    const cookie = answer.headers.getSetCookie().find((value) => value.startsWith('pinler-id.session_token='));
    if (!cookie) throw new Error('The old sign-in made no session: ' + answer.status);
    return cookie.split(';')[0].slice('pinler-id.session_token='.length);
  };
  const people = {};
  const remember = async (name, session, kind) => {
    const member = await browser.member(session);
    people[name] = { name, kind, session, userId: member.userId, tenant: member.tenant };
    book.add(member.userId, '<person:' + name + '>');
    book.add(session, '<session:' + name + '>');
  };
  for (const name of accounts) {
    const asked = await call('/api/auth/sign-in/magic-link', { method: 'POST', body: JSON.stringify({ email: name + '@example.test', callbackURL: '/' }) });
    if (asked.status !== 200) throw new Error('The old sign-in refused a mail link: ' + asked.status);
    await remember(name, sessionOf(await call(mailbox.latestPath('/magic-link/verify'))), 'account');
  }
  for (const name of visitors) {
    await remember(name, sessionOf(await call('/api/auth/sign-in/anonymous', { method: 'POST', body: '{}' })), 'visitor');
  }
  const owner = people.owner;
  const { workspaceMembers } = parts.schema;
  await storage.db.insert(workspaceMembers).values([
    { tenant: owner.tenant, userId: people.editor.userId, role: 'editor', invitedBy: owner.userId },
    { tenant: owner.tenant, userId: people.viewer.userId, role: 'viewer', invitedBy: owner.userId },
    { tenant: owner.tenant, userId: people['co-owner'].userId, role: 'owner', invitedBy: owner.userId },
    { tenant: 'acme', userId: people.editor.userId, role: 'viewer' },
  ]);
  const made = {};
  const key = async (name, person, scope) => {
    const created = await keys.create(people[person].userId, { name: 'Key ' + name, scope });
    made[name] = { name, owner: person, scope, key: created.key, id: created.record.id };
    book.add(created.key, '<key:' + name + '>');
  };
  await key('read', 'owner', 'read');
  await key('research', 'owner', 'research');
  await key('revoked', 'owner', 'read');
  await key('expired', 'owner', 'research');
  await key('of-unverified', 'unverified', 'read');
  await key('of-bound', 'bound', 'read');
  await keys.revoke(owner.userId, made.revoked.id);
  await sql("update account_integration_keys set expires_at = now() - interval '1 second' where id = $1", [made.expired.id]);
  await sql('update auth_users set email_verified = false where id = $1', [people.unverified.userId]);
  await sql("update auth_sessions set expires_at = now() - interval '1 second' where user_id = $1 or user_id = $2",
    [people.ended.userId, people['visitor-ended'].userId]);
  const signedOut = people['signed-out'];
  const out = await call('/api/auth/sign-out', { method: 'POST', body: '{}', headers: { cookie: 'pinler-id.session_token=' + signedOut.session } });
  if (out.status !== 200) throw new Error('The old sign-out refused: ' + out.status);
  const value = owner.session;
  const unsigned = decodeURIComponent(value).split('.')[0];
  const altered = value.slice(0, 10) + (value[10] === 'A' ? 'B' : 'A') + value.slice(11);
  book.add(unsigned, '<session-without-signature:owner>');
  book.add(altered, '<session-altered:owner>');
  for (const [name, tenant] of Object.entries({ owner: owner.tenant, acme: 'acme' })) {
    book.add(parts.limits.clientKey('tenant', tenant), '<counted:' + name + '>');
  }
  return { people, keys: made, unsigned, altered };
}

function worldDescription(world) {
  const states = { 'signed-out': 'signed out', ended: 'session ended', unverified: 'address not verified', 'visitor-ended': 'session ended' };
  const people = Object.fromEntries(Object.values(world.people).map((one) => [one.name, {
    kind: one.kind, email: one.kind === 'account' ? one.name + '@example.test' : null, state: states[one.name] ?? 'signed in',
    own_workspace: one.tenant,
  }]));
  const memberships = [
    { workspace: world.people.owner.tenant, person: 'editor', role: 'editor' },
    { workspace: world.people.owner.tenant, person: 'viewer', role: 'viewer' },
    { workspace: world.people.owner.tenant, person: 'co-owner', role: 'owner' },
    { workspace: 'acme', person: 'editor', role: 'viewer' },
  ];
  const keyStates = { revoked: 'revoked', expired: 'ended a second ago', 'of-unverified': 'owner address not verified' };
  const keys = Object.fromEntries(Object.values(world.keys).map((one) => [one.name, {
    owner: one.owner, scope: one.scope, made_for: world.people[one.owner].tenant, state: keyStates[one.name] ?? 'works',
  }]));
  return { people, memberships, keys };
}

const signIn = (smtp) => ({ PINLER_AUTH_URL: authUrl, PINLER_AUTH_SECRET: authSecret, PINLER_AUTH_SMTP_URL: smtp,
  PINLER_AUTH_EMAIL_FROM: 'Pinler <local@example.test>' });

function serverSettings(smtp, world) {
  const keysOf = (entries) => ({ PINLER_API_KEYS: JSON.stringify(entries) });
  return {
    accounts: { ...keysOf(operatorKeys), ...signIn(smtp) },
    bound: { ...keysOf(operatorKeys), ...signIn(smtp), PINLER_AUTH_WORKSPACE_BINDINGS: JSON.stringify({ [world.people.bound.userId]: 'globex' }) },
    overlap: { ...keysOf({ acme: operatorKeys.acme, shared: world.keys.read.key, gone: world.keys.revoked.key, shaped: unknownKey }),
      ...signIn(smtp) },
    demo: { ...keysOf({ acme: operatorKeys.acme }), ...signIn(smtp), PINLER_DEMO: 'true', PINLER_DEMO_SECRET: demoSecret },
    'keys-only': keysOf({ acme: operatorKeys.acme }),
    'failing-store': { ...keysOf(operatorKeys), ...signIn(smtp) },
  };
}

// The cases of one server: [name, tags, route, method, headers, old test]. A header is [name, value].
function requestCases(world, demoKeys) {
  const { people: p, keys: k } = world;
  const op = (name) => ['authorization', 'Bearer ' + operatorKeys[name]];
  const bearer = (value) => ['authorization', 'Bearer ' + value];
  const key = (name) => bearer(k[name].key);
  const session = (name) => ['authorization', 'PinlerSession ' + p[name].session];
  const workspace = (value) => ['x-pinler-workspace', value];
  const shared = workspace(p.owner.tenant);
  const keysTest = 'apps/api/test/account-integration-keys.test.mjs';
  const visitorTest = 'apps/api/test/anonymous-start.test.mjs';
  const membersTest = 'apps/api/test/workspace-members.test.mjs';
  const demoTest = 'apps/api/test/demo.test.mjs';
  const accountRoutes = [
    ['PATCH /v1/providers/:providerId/settings', 132], ['PUT /v1/github-connection', 137],
    ['POST /v1/projects/:id/content/cms-connections', 138], ['POST /v1/projects/:id/content/webhooks', 139],
    ['POST /v1/projects/:id/buyer-questions/track', 140], ['POST /v1/projects/:id/submissions/report/share', 141],
    ['POST /v1/projects/:id/submissions/badge', 142], ['POST /v1/workspace/invitations', 143], ['POST /v1/invitations/accept', 144],
    ['POST /v1/projects/:id/schedules', 153], ['POST /v1/projects/:id/agency-reports', 155],
  ];
  return {
    accounts: [
      ['no credential', ['row 14'], 'probe/plain', 'GET', []],
      ['a scheme the guard does not know', ['row 14'], 'probe/plain', 'GET', [['authorization', 'Basic ' + junk(40)]]],
      ['a bearer value nobody holds', ['row 14'], 'probe/plain', 'GET', [bearer(junk(40))]],
      ['an operator key', ['row 5'], 'probe/plain', 'GET', [op('acme')]],
      ['an operator key behind bearer in small letters', ['row 5', 'shape'], 'probe/plain', 'GET', [['authorization', 'bearer ' + operatorKeys.acme]]],
      ['an operator key behind bearer in capitals', ['row 5', 'shape'], 'probe/plain', 'GET', [['authorization', 'BEARER ' + operatorKeys.acme]]],
      ['an operator key after two spaces', ['row 14', 'shape'], 'probe/plain', 'GET', [['authorization', 'Bearer  ' + operatorKeys.acme]]],
      ['an operator key after a tab', ['row 14', 'shape'], 'probe/plain', 'GET', [['authorization', 'Bearer\t' + operatorKeys.acme]]],
      ['an operator key with a space after it', ['row 5', 'shape'], 'probe/plain', 'GET', [['authorization', 'Bearer ' + operatorKeys.acme + ' ']]],
      ['the shortest operator key, 32 characters', ['row 5', 'shape'], 'probe/plain', 'GET', [op('shortest')]],
      ['the longest operator key, 512 characters', ['row 5', 'shape'], 'probe/plain', 'GET', [op('longest')]],
      ['a bearer value of 31 characters', ['row 14', 'shape'], 'probe/plain', 'GET', [bearer(junk(31))]],
      ['a bearer value of 513 characters', ['row 14', 'shape'], 'probe/plain', 'GET', [bearer(junk(513))]],
      ['a bearer value with a space inside', ['row 14', 'shape'], 'probe/plain', 'GET', [bearer(junk(20) + ' ' + junk(20))]],
      ['a bearer value of letters outside ASCII', ['row 14', 'shape'], 'probe/plain', 'GET', [bearer('é'.repeat(32))]],
      ['two authorization headers, the operator key first', ['row 5', 'shape'], 'probe/plain', 'GET', [op('acme'), bearer(junk(40))]],
      ['two authorization headers, the operator key second', ['row 14', 'shape'], 'probe/plain', 'GET', [bearer(junk(40)), op('acme')]],
      ['an empty authorization header', ['row 14', 'shape'], 'probe/plain', 'GET', [['authorization', '']]],
      ['a value shaped like an integration key that nobody holds', ['row 14'], 'probe/plain', 'GET', [bearer(unknownKey)]],
      ['an operator key on a route for owners', ['row 5'], 'probe/owners', 'POST', [op('acme')]],
      ['an operator key on a route that needs an account', ['row 5'], 'probe/account', 'POST', [op('acme')]],
      ['an operator key on a route for research keys', ['row 5'], 'probe/research', 'POST', [op('acme')]],
      ['an operator key with a workspace header', ['row 5', 'header'], 'probe/plain', 'GET', [op('acme'), workspace('globex')]],
      ['an operator key with a malformed workspace header', ['row 5', 'header'], 'probe/plain', 'GET', [op('acme'), workspace('Not A Name')]],
      ['an operator key on a route the demo refuses, demo off', ['row 5', 'demo'], 'probe/demo', 'POST', [op('acme')]],
      ['no credential on a route the demo refuses, demo off', ['row 14', 'demo'], 'probe/demo', 'POST', []],
      ['a demo role key while the demo is off', ['row 14', 'demo'], 'probe/plain', 'GET', [bearer(demoKeys.founder)], demoTest + ':43'],
      ['a read key on a route not open to keys', ['row 2'], 'probe/plain', 'GET', [key('read')]],
      ['a read key on a read route', ['row 4'], 'probe/read', 'GET', [key('read')]],
      ['a read key changes through a read route', ['row 4'], 'probe/read', 'POST', [key('read')]],
      ['a read key behind bearer in small letters', ['row 4', 'shape'], 'probe/read', 'GET', [['authorization', 'bearer ' + k.read.key]]],
      ['a read key on a research route', ['row 3'], 'probe/research', 'POST', [key('read')]],
      ['a research key on a research route', ['row 4'], 'probe/research', 'POST', [key('research')]],
      ['a research key on a read route', ['row 4'], 'probe/read', 'GET', [key('research')]],
      ['a research key on a route not open to keys', ['row 2'], 'probe/plain', 'POST', [key('research')]],
      ['a research key on a route for owners', ['row 2'], 'probe/owners', 'POST', [key('research')]],
      ['a read key on a read route for owners', ['row 4', 'order'], 'probe/read-owners', 'POST', [key('read')]],
      ['a read key on a read route that needs an account', ['row 4', 'order'], 'probe/read-account', 'POST', [key('read')]],
      ['a read key on a read route of a group that needs an account', ['row 4', 'order'], 'account-group/read', 'POST', [key('read')]],
      ['a revoked key', ['row 1'], 'probe/read', 'GET', [key('revoked')]],
      ['a revoked key on a route not open to keys', ['row 1', 'order'], 'probe/plain', 'GET', [key('revoked')]],
      ['a key past its end', ['row 1'], 'probe/research', 'GET', [key('expired')], keysTest + ':114'],
      ['a key whose owner no longer has a verified address', ['row 1'], 'probe/read', 'GET', [key('of-unverified')], keysTest + ':131'],
      ['a key of a person whose workspace was not changed', ['row 4'], 'probe/read', 'GET', [key('of-bound')]],
      ['a read key with a workspace header', ['row 4', 'header'], 'probe/read', 'GET', [key('read'), workspace('acme')]],
      ['a read key with a malformed workspace header', ['row 4', 'header'], 'probe/read', 'GET', [key('read'), workspace('')]],
      ['a session in the own workspace', ['row 13'], 'probe/plain', 'GET', [session('owner')]],
      ['a session behind the scheme in small letters', ['row 14', 'shape'], 'probe/plain', 'GET', [['authorization', 'pinlersession ' + p.owner.session]]],
      ['a session value of 31 characters', ['row 14', 'shape'], 'probe/plain', 'GET', [['authorization', 'PinlerSession ' + junk(31)]]],
      ['a session value without its signature', ['row 6', 'shape'], 'probe/plain', 'GET', [['authorization', 'PinlerSession ' + world.unsigned]]],
      ['a session value with one character changed', ['row 6', 'shape'], 'probe/plain', 'GET', [['authorization', 'PinlerSession ' + world.altered]]],
      ['a session value with a character the lookup does not take', ['row 6', 'shape'], 'probe/plain', 'GET', [['authorization', 'PinlerSession ' + junk(32) + '!']]],
      ['a session value behind bearer', ['row 14'], 'probe/plain', 'GET', [bearer(p.owner.session)]],
      ['an operator key behind the session scheme', ['row 6'], 'probe/plain', 'GET', [['authorization', 'PinlerSession ' + operatorKeys.acme]]],
      ['an owner on a route for owners', ['row 13'], 'probe/owners', 'POST', [session('owner')]],
      ['an owner who names the own workspace', ['row 13', 'header'], 'probe/owners', 'POST', [session('owner'), shared]],
      ['an owner who names a workspace not joined', ['row 10', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('acme')]],
      ['an editor in the own workspace', ['row 13'], 'probe/owners', 'POST', [session('editor')]],
      ['an editor reads a joined workspace', ['row 13', 'header'], 'probe/plain', 'GET', [session('editor'), shared]],
      ['an editor changes a joined workspace', ['row 13', 'header'], 'probe/plain', 'POST', [session('editor'), shared]],
      ['an editor on a route for owners', ['row 12'], 'probe/owners', 'POST', [session('editor'), shared]],
      ['an editor who is a viewer in a named workspace', ['row 11', 'header'], 'probe/plain', 'POST', [session('editor'), workspace('acme')]],
      ['a viewer reads', ['row 13'], 'probe/plain', 'GET', [session('viewer'), shared]],
      ['a viewer asks for the head', ['row 13'], 'probe/plain', 'HEAD', [session('viewer'), shared]],
      ['a viewer posts', ['row 11'], 'probe/plain', 'POST', [session('viewer'), shared], membersTest + ':70'],
      ['a viewer puts', ['row 11'], 'probe/plain', 'PUT', [session('viewer'), shared]],
      ['a viewer patches', ['row 11'], 'probe/plain', 'PATCH', [session('viewer'), shared]],
      ['a viewer deletes', ['row 11'], 'probe/plain', 'DELETE', [session('viewer'), shared]],
      ['a viewer asks for the options', ['row 11'], 'probe/plain', 'OPTIONS', [session('viewer'), shared]],
      ['a viewer changes what is open to viewers', ['row 13'], 'probe/viewers', 'POST', [session('viewer'), shared]],
      ['a viewer changes on a route for owners', ['row 11', 'order'], 'probe/owners', 'POST', [session('viewer'), shared]],
      ['a viewer reads on a route for owners', ['row 12', 'order'], 'probe/owners', 'GET', [session('viewer'), shared]],
      ['a viewer changes on a route for owners open to viewers', ['row 12', 'order'], 'probe/owners-viewers', 'POST', [session('viewer'), shared]],
      ['a viewer in the own workspace', ['row 13'], 'probe/owners', 'POST', [session('viewer')]],
      ['an owner by membership on a route for owners', ['row 13', 'header'], 'probe/owners', 'POST', [session('co-owner'), shared]],
      ['a person who did not join', ['row 10', 'header'], 'probe/plain', 'GET', [session('outsider'), shared], membersTest + ':54'],
      ['an empty workspace header', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('')], membersTest + ':57'],
      ['a workspace header with spaces', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('Has Spaces')], membersTest + ':57'],
      ['a personal workspace name too short', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('user:short')], membersTest + ':57'],
      ['a workspace name of 81 characters', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('a'.repeat(81))], membersTest + ':57'],
      ['two workspaces in one header', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('two,workspaces')], membersTest + ':57'],
      ['a workspace name of 80 characters', ['row 10', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('a'.repeat(80))]],
      ['a personal workspace name of 16 characters', ['row 10', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('user:' + 'a'.repeat(16))]],
      ['a personal workspace name of 64 characters', ['row 10', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('user:' + 'a'.repeat(64))]],
      ['a personal workspace name of 65 characters', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('user:' + 'a'.repeat(65))]],
      ['a workspace name in capitals', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('ACME')]],
      ['a workspace name that starts with a dash', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('-acme')]],
      ['a workspace name outside ASCII', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace('ümlaut')]],
      ['the own workspace in capitals', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), workspace(p.owner.tenant.replace('user:', 'USER:'))]],
      ['the workspace header sent twice with the same name', ['row 9', 'header'], 'probe/plain', 'GET', [session('editor'), shared, shared]],
      ['the workspace header sent twice, the own one first', ['row 9', 'header'], 'probe/plain', 'GET', [session('owner'), shared, workspace('acme')]],
      ['a signed-out session', ['row 6'], 'probe/plain', 'GET', [session('signed-out')]],
      ['a session past its end', ['row 6'], 'probe/plain', 'GET', [session('ended')]],
      ['a session of a person whose address is not verified', ['row 6'], 'probe/plain', 'GET', [session('unverified')]],
      ['a visitor reads', ['row 13'], 'probe/plain', 'GET', [session('visitor')]],
      ['a visitor on a route for owners', ['row 13'], 'probe/owners', 'POST', [session('visitor')]],
      ['a visitor on a route that needs an account', ['row 8'], 'probe/account', 'POST', [session('visitor')]],
      ['a visitor on a route for owners that needs an account', ['row 8'], 'probe/owners-account', 'POST', [session('visitor')]],
      ['a visitor reads a route that needs an account', ['row 8'], 'probe/account', 'GET', [session('visitor')]],
      ['a visitor with an empty workspace header on a route that needs an account', ['row 8', 'order'], 'probe/account', 'POST', [session('visitor'), workspace('')]],
      ['a visitor with an empty workspace header', ['row 9', 'header'], 'probe/plain', 'GET', [session('visitor'), workspace('')]],
      ['a visitor who names a workspace', ['row 10', 'header'], 'probe/plain', 'GET', [session('visitor'), workspace('acme')]],
      ['a visitor on a group that needs an account', ['row 8'], 'account-group/inherits', 'POST', [session('visitor')]],
      ['a visitor on a route of that group with its own action', ['row 8'], 'account-group/own', 'POST', [session('visitor')]],
      ['a visitor on a read route', ['row 13'], 'probe/read', 'GET', [session('visitor')]],
      ['a visitor on a read route that needs an account', ['row 8'], 'probe/read-account', 'POST', [session('visitor')]],
      ['a visitor past the end of the visit', ['row 6'], 'probe/plain', 'GET', [session('visitor-ended')]],
      ['an account on a route that needs an account', ['row 13'], 'probe/account', 'POST', [session('owner')]],
      ['an account on a group that needs an account', ['row 13'], 'account-group/inherits', 'POST', [session('owner')]],
      ['a free tool without a credential', ['free tools'], 'free/read', 'GET', []],
      ['a free tool with an empty authorization header', ['free tools', 'shape'], 'free/read', 'GET', [['authorization', '']]],
      ['a free tool with a wrong credential', ['free tools', 'row 14'], 'free/read', 'GET', [bearer(junk(40))]],
      ['a free tool with an operator key', ['free tools', 'row 5'], 'free/read', 'GET', [op('acme')]],
      ['a free tool with a read key', ['free tools', 'row 4'], 'free/read', 'GET', [key('read')]],
      ['a free tool with a revoked key', ['free tools', 'row 1'], 'free/read', 'GET', [key('revoked')]],
      ['a free tool without a read mark and a key', ['free tools', 'row 2'], 'free/plain', 'GET', [key('research')]],
      ['a free tool with a session', ['free tools', 'row 13'], 'free/read', 'GET', [session('owner')]],
      ['a free tool with a visitor session', ['free tools', 'row 13'], 'free/read', 'GET', [session('visitor')], visitorTest + ':130'],
      ['a free tool with an ended session', ['free tools', 'row 6'], 'free/read', 'GET', [session('ended')]],
      ['a free tool with a bad workspace header', ['free tools', 'row 9'], 'free/read', 'GET', [session('owner'), workspace('')]],
      ['a viewer posts to a free tool open to viewers', ['free tools', 'row 13'], 'free/viewers', 'POST', [session('viewer'), shared], membersTest + ':72'],
      ['a viewer posts to a free tool not open to viewers', ['free tools', 'row 11'], 'free/plain', 'POST', [session('viewer'), shared]],
      ['a read key on runs', ['row 3'], 'real/POST /v1/projects/:id/runs', 'POST', [key('read')], keysTest + ':89'],
      ['a read key on estimates', ['row 3'], 'real/POST /v1/projects/:id/estimates', 'POST', [key('read')], keysTest + ':93'],
      ['a research key on estimates', ['row 4'], 'real/POST /v1/projects/:id/estimates', 'POST', [key('research')], keysTest + ':95'],
      ['a research key on runs', ['row 4'], 'real/POST /v1/projects/:id/runs', 'POST', [key('research')], keysTest + ':96'],
      ['a read key writes a brief', ['row 3'], 'real/POST /v1/projects/:id/briefs', 'POST', [key('read')], keysTest + ':104'],
      ['a research key writes a brief', ['row 4'], 'real/POST /v1/projects/:id/briefs', 'POST', [key('research')], keysTest + ':105'],
      ['a read key reads the briefs', ['row 4'], 'real/GET /v1/projects/:id/briefs', 'GET', [key('read')], keysTest + ':106'],
      ['a research key reads the usage', ['row 2'], 'real/GET /v1/usage', 'GET', [key('research')], keysTest + ':107'],
      ['a research key makes a project', ['row 2'], 'real/POST /v1/projects', 'POST', [key('research')], keysTest + ':107'],
      ['a research key reads provider settings', ['row 2'], 'real/GET /v1/providers/:providerId/settings', 'GET', [key('research')], keysTest + ':108'],
      ['a research key makes a schedule', ['row 2'], 'real/POST /v1/projects/:id/schedules', 'POST', [key('research')], keysTest + ':108'],
      ['a research key makes an agency report', ['row 2'], 'real/POST /v1/projects/:id/agency-reports', 'POST', [key('research')], keysTest + ':109'],
      ['an operator key reads the usage', ['row 5'], 'real/GET /v1/usage', 'GET', [op('acme')], keysTest + ':112'],
      ['a read key reads a project', ['row 4'], 'real/GET /v1/projects/:id', 'GET', [key('read')], keysTest + ':85'],
      ['a read key reads the providers', ['row 4'], 'real/GET /v1/providers', 'GET', [key('read')], keysTest + ':80'],
      ['a viewer makes a project', ['row 11'], 'real/POST /v1/projects', 'POST', [session('viewer'), shared], membersTest + ':70'],
      ['an editor makes a project in a joined workspace', ['row 13'], 'real/POST /v1/projects', 'POST', [session('editor'), shared], membersTest + ':65'],
      ['a viewer uses the readability tool', ['free tools', 'row 13'], 'real/POST /v1/public-tools/readability', 'POST', [session('viewer'), shared], membersTest + ':72'],
      ...accountRoutes.map(([name, line]) => [
        'a visitor on ' + name, ['row 8'], 'real/' + name, name.split(' ')[0], [session('visitor')], visitorTest + ':' + line,
      ]),
    ],
    bound: [
      ['a key made before the workspace of its owner changed', ['row 1'], 'probe/read', 'GET', [key('of-bound')], keysTest + ':127'],
      ['a session of a person bound to a named workspace', ['row 13'], 'probe/owners', 'POST', [session('bound')]],
      ['a bound person who names the personal workspace', ['row 10', 'header'], 'probe/plain', 'GET', [session('bound'), workspace(p.bound.tenant)]],
      ['a bound person who names the bound workspace', ['row 13', 'header'], 'probe/plain', 'GET', [session('bound'), workspace('globex')]],
      ['a key of a person whose workspace did not change', ['row 4'], 'probe/read', 'GET', [key('read')]],
    ],
    overlap: [
      ['a stored key that is also an operator key, on a route not open to keys', ['row 2', 'order'], 'real/GET /v1/usage', 'GET', [key('read')], keysTest + ':124'],
      ['a stored key that is also an operator key, on a read route', ['row 4', 'order'], 'probe/read', 'GET', [key('read')]],
      ['a revoked key that is also an operator key', ['row 1', 'order'], 'real/GET /v1/usage', 'GET', [key('revoked')], keysTest + ':138'],
      ['an operator key shaped like an integration key that nobody stored', ['row 5'], 'probe/plain', 'GET', [bearer(unknownKey)]],
    ],
    demo: [
      ['no credential on a route the demo refuses', ['demo', 'order'], 'probe/demo', 'POST', []],
      ['a wrong credential on a route the demo refuses', ['demo', 'order'], 'probe/demo', 'POST', [bearer(junk(40))]],
      ['an operator key on a route the demo refuses', ['demo'], 'probe/demo', 'POST', [op('acme')]],
      ['a demo role key on a route the demo refuses', ['demo'], 'probe/demo', 'GET', [bearer(demoKeys.founder)]],
      ['a visitor on a route the demo refuses that needs an account', ['demo', 'order'], 'probe/demo-account', 'POST', [session('visitor')]],
      ['a group the demo refuses', ['demo'], 'demo-group/inherits', 'GET', [bearer(demoKeys.founder)]],
      ['a route of that group with its own sentence', ['demo'], 'demo-group/own', 'GET', [bearer(demoKeys.founder)]],
      ['a free tool in the demo', ['demo', 'free tools'], 'free/read', 'GET', []],
      ['provider settings in the demo', ['demo'], 'real/PATCH /v1/providers/:providerId/settings', 'PATCH', [bearer(demoKeys['marketing-lead'])], demoTest + ':65'],
      ['no credential on another route in the demo', ['row 14'], 'probe/plain', 'GET', []],
      ...Object.keys(demoKeys).map((role) => ['the role key of ' + role, ['row 5'], 'probe/owners', 'POST', [bearer(demoKeys[role])], demoTest + ':51']),
      ['a role key with a workspace header', ['row 5', 'header'], 'probe/plain', 'GET', [bearer(demoKeys.founder), workspace('demo-marketing-lead')]],
      ['an operator key in the demo', ['row 5'], 'probe/plain', 'GET', [op('acme')]],
      ['a session in the demo', ['row 13'], 'probe/plain', 'GET', [session('owner')]],
      ['a role key without its first character', ['row 14', 'shape'], 'probe/plain', 'GET', [bearer(demoKeys.founder.slice(1))]],
    ],
    'keys-only': [
      ['a session where no sign-in method is set up', ['row 6'], 'probe/plain', 'GET', [session('owner')]],
      ['a visitor where no sign-in method is set up', ['row 6'], 'probe/plain', 'GET', [session('visitor')]],
      ['an operator key where no sign-in method is set up', ['row 5'], 'probe/plain', 'GET', [op('acme')]],
      ['an integration key where no sign-in method is set up', ['row 4'], 'probe/read', 'GET', [key('read')]],
    ],
    'failing-store': [
      ['a session while the store fails', ['row 7'], 'probe/plain', 'GET', [session('owner')]],
      ['a visitor while the store fails', ['row 7'], 'probe/plain', 'GET', [session('visitor')]],
      ['an integration key while the store fails', ['row 1', 'store'], 'probe/read', 'GET', [key('read')]],
      ['a value shaped like an integration key while the store fails', ['row 14', 'store'], 'probe/plain', 'GET', [bearer(unknownKey)]],
      ['an operator key while the store fails', ['row 5'], 'probe/plain', 'GET', [op('acme')]],
      ['no credential while the store fails', ['row 14'], 'probe/plain', 'GET', []],
    ],
  };
}

// A real old operation is asked at the made-up route that carries its marks.
function routeKey(routes, route) {
  if (!route.startsWith('real/')) return route;
  const slug = slugOf(route.slice('real/'.length));
  return routes['real/' + slug] ? 'real/' + slug : 'real-free/' + slug;
}

async function askServer(probe, seen, cases, routes, server) {
  const answers = [];
  for (const [name, tags, route, method, headers, from] of cases) {
    const key = routeKey(routes, route);
    if (!routes[key]) throw new Error('No route ' + route);
    seen.put = null;
    const answer = await ask(probe.port, method, '/' + key, headers);
    const allowed = answer.status === 200;
    const input = { name, tags, ...(from ? { from } : {}), server, route: key, method, headers };
    answers.push({ input: [input], output: { status: answer.status, body: allowed ? null : answer.body, put: allowed ? seen.put : null } });
  }
  return answers;
}

// Each start case: [name, tags, settings]. The settings stand alone: nothing else is set but `NODE_ENV=test`.
function startCases(demoKeys) {
  const keys = (entries) => ({ PINLER_API_KEYS: JSON.stringify(entries) });
  const good = keys({ acme: 'k'.repeat(40) });
  const mail = { PINLER_AUTH_SMTP_URL: 'smtp://mail.example.test:25', PINLER_AUTH_EMAIL_FROM: 'Pinler <local@example.test>' };
  const site = { PINLER_AUTH_URL: 'https://pinler.example.test', PINLER_AUTH_SECRET: 's'.repeat(32) };
  const signIn = { ...mail, ...site };
  const demo = { PINLER_DEMO: 'true', PINLER_DEMO_SECRET: demoSecret };
  const person = 'a'.repeat(16);
  const bindings = (entries) => ({ ...good, PINLER_AUTH_WORKSPACE_BINDINGS: typeof entries === 'string' ? entries : JSON.stringify(entries) });
  const everId = { PINLER_EVER_ID_ISSUER: 'https://id.example.test', PINLER_EVER_ID_CLIENT_ID: 'pinler', PINLER_EVER_ID_CLIENT_SECRET: 'e'.repeat(32) };
  return [
    ['one operator key', ['start 1'], good],
    ['no operator keys, no sign-in method, no demo', ['start 1'], {}],
    ['empty operator keys', ['start 1'], { PINLER_API_KEYS: '' }],
    ['an empty object of operator keys', ['start 1'], keys({})],
    ['operator keys as a list', ['start 1'], { PINLER_API_KEYS: '[]' }],
    ['operator keys as a text', ['start 1'], { PINLER_API_KEYS: '"acme"' }],
    ['operator keys as null', ['start 1'], { PINLER_API_KEYS: 'null' }],
    ['operator keys that are no JSON', ['start 1'], { PINLER_API_KEYS: 'acme=' + 'k'.repeat(40) }],
    ['no operator keys with a sign-in method', ['start 1', 'methods'], signIn],
    ['an empty object of operator keys with a sign-in method', ['start 1'], { ...keys({}), ...signIn }],
    ['operator keys as null with a sign-in method', ['start 1'], { PINLER_API_KEYS: 'null', ...signIn }],
    ['no operator keys in the demo', ['start 1', 'start 8'], demo],
    ['a workspace name of 80 characters', ['start 2'], keys({ ['a'.repeat(80)]: 'k'.repeat(40) })],
    ['a workspace name of 81 characters', ['start 2'], keys({ ['a'.repeat(81)]: 'k'.repeat(40) })],
    ['a workspace name of one digit', ['start 2'], keys({ 9: 'k'.repeat(40) })],
    ['an empty workspace name', ['start 2'], keys({ '': 'k'.repeat(40) })],
    ['a workspace name in capitals', ['start 2'], keys({ Acme: 'k'.repeat(40) })],
    ['a workspace name that starts with a dash', ['start 2'], keys({ '-acme': 'k'.repeat(40) })],
    ['a workspace name with an underscore', ['start 2'], keys({ acme_one: 'k'.repeat(40) })],
    ['a personal workspace name', ['start 2'], keys({ ['user:' + person]: 'k'.repeat(40) })],
    ['a workspace name outside ASCII', ['start 2'], keys({ ümlaut: 'k'.repeat(40) })],
    ['a key of 31 characters', ['start 2'], keys({ acme: 'k'.repeat(31) })],
    ['a key of 32 characters', ['start 2'], keys({ acme: 'k'.repeat(32) })],
    ['a key of 512 characters', ['start 2'], keys({ acme: 'k'.repeat(512) })],
    ['a key of 513 characters', ['start 2'], keys({ acme: 'k'.repeat(513) })],
    ['a key with a space', ['start 2'], keys({ acme: 'k'.repeat(20) + ' ' + 'k'.repeat(20) })],
    ['a key of the first and last printable characters', ['start 2'], keys({ acme: '!' + 'k'.repeat(30) + '~' })],
    ['a key outside ASCII', ['start 2'], keys({ acme: 'é'.repeat(32) })],
    ['a key that is a number', ['start 2'], keys({ acme: 12345678901234567890123456789012 })],
    ['two workspaces with the same key', ['start 2'], keys({ acme: 'k'.repeat(40), globex: 'k'.repeat(40) })],
    ['a key equal to a demo role key, demo on', ['start 3'], { ...keys({ acme: demoKeys.founder }), ...demo }],
    ['a key equal to a demo role key, demo off', ['start 3'], { ...keys({ acme: demoKeys.founder }), PINLER_DEMO_SECRET: demoSecret }],
    ['a sign-in address with a slash', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'https://pinler.example.test/' }],
    ['a sign-in address with a path', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'https://pinler.example.test/app' }],
    ['a sign-in address with a query', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'https://pinler.example.test/?a=1' }],
    ['a sign-in address with a fragment', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'https://pinler.example.test/#a' }],
    ['a sign-in address with a user', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'https://someone@pinler.example.test' }],
    ['a sign-in address with a port', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'https://pinler.example.test:8443' }],
    ['a sign-in address over http', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'http://pinler.example.test' }],
    ['a sign-in address over http on this computer', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'http://localhost:3000' }],
    ['a sign-in address over http on 127.0.0.1', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'http://127.0.0.1:3000' }],
    ['a sign-in address over http on ::1', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'http://[::1]:3000' }],
    ['a sign-in address over http on this computer in production', ['start 4'], { ...good, ...signIn, NODE_ENV: 'production', PINLER_AUTH_URL: 'http://localhost:3000' }],
    ['a sign-in address over another scheme', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'ftp://pinler.example.test' }],
    ['a sign-in address that is no address', ['start 4'], { ...good, ...signIn, PINLER_AUTH_URL: 'pinler.example.test' }],
    ['a wrong sign-in address without a sign-in method', ['start 4'], { ...good, PINLER_AUTH_URL: 'http://pinler.example.test' }],
    ['an issuer over http', ['start 4'], { ...good, ...site, ...everId, PINLER_EVER_ID_ISSUER: 'http://id.example.test' }],
    ['an issuer with a path', ['start 4'], { ...good, ...site, ...everId, PINLER_EVER_ID_ISSUER: 'https://id.example.test/realm' }],
    ['a sign-in method without the address', ['start 5'], { ...good, ...mail, PINLER_AUTH_SECRET: 's'.repeat(32) }],
    ['a sign-in method without the secret', ['start 5'], { ...good, ...mail, PINLER_AUTH_URL: 'https://pinler.example.test' }],
    ['a secret of 31 characters', ['start 5'], { ...good, ...signIn, PINLER_AUTH_SECRET: 's'.repeat(31) }],
    ['a secret of 32 characters', ['start 5', 'methods'], { ...good, ...signIn }],
    ['the public address in place of the sign-in address', ['start 5'], { ...good, ...mail, PINLER_AUTH_SECRET: 's'.repeat(32), PINLER_PUBLIC_URL: 'https://pinler.example.test' }],
    ['mail without a sender', ['start 5', 'methods'], { ...good, PINLER_AUTH_SMTP_URL: mail.PINLER_AUTH_SMTP_URL }],
    ['mail with both mail methods switched off', ['start 5', 'methods'], { ...good, ...mail, PINLER_AUTH_EMAIL_PASSWORD: 'false', PINLER_AUTH_MAGIC_LINK: 'false' }],
    ['mail with the password switched off', ['start 5', 'methods'], { ...good, ...signIn, PINLER_AUTH_EMAIL_PASSWORD: 'false' }],
    ['mail with the mail link switched off', ['start 5', 'methods'], { ...good, ...signIn, PINLER_AUTH_MAGIC_LINK: 'false' }],
    ['mail with the mail link switched off in capitals', ['start 5', 'methods'], { ...good, ...signIn, PINLER_AUTH_MAGIC_LINK: 'FALSE' }],
    ['Ever ID with everything', ['start 5', 'methods'], { ...good, ...site, ...everId }],
    ['Ever ID without the address', ['start 5'], { ...good, ...everId }],
    ['Ever ID without a client secret', ['start 5', 'methods'], { ...good, ...everId, PINLER_EVER_ID_CLIENT_SECRET: '' }],
    ['a social provider without the address', ['start 5'], { ...good, PINLER_AUTH_GITHUB_CLIENT_ID: 'gh', PINLER_AUTH_GITHUB_CLIENT_SECRET: 'g'.repeat(32) }],
    ['a social provider without a secret', ['start 5', 'methods'], { ...good, PINLER_AUTH_GITHUB_CLIENT_ID: 'gh' }],
    ['every social provider', ['start 5', 'methods'], { ...good, ...site, ...Object.fromEntries(['GOOGLE', 'GITHUB', 'FACEBOOK', 'LINKEDIN']
      .flatMap((name) => [['PINLER_AUTH_' + name + '_CLIENT_ID', name.toLowerCase()], ['PINLER_AUTH_' + name + '_CLIENT_SECRET', 'p'.repeat(32)]])) }],
    ['bindings that are no JSON', ['start 6'], bindings('acme')],
    ['bindings as a list', ['start 6'], bindings('[]')],
    ['bindings as a text', ['start 6'], bindings('"acme"')],
    ['bindings as null', ['start 6'], bindings('null')],
    ['empty bindings', ['start 6'], bindings({})],
    ['a binding of a person id of 16 characters', ['start 7'], bindings({ [person]: 'acme' })],
    ['a binding of a person id of 15 characters', ['start 7'], bindings({ ['a'.repeat(15)]: 'acme' })],
    ['a binding of a person id of 64 characters', ['start 7'], bindings({ ['A-'.repeat(32)]: 'acme' })],
    ['a binding of a person id of 65 characters', ['start 7'], bindings({ ['a'.repeat(65)]: 'acme' })],
    ['a binding of a person id with an underscore', ['start 7'], bindings({ ['a'.repeat(15) + '_']: 'acme' })],
    ['a binding to a workspace name in capitals', ['start 7'], bindings({ [person]: 'Acme' })],
    ['a binding to a personal workspace', ['start 7'], bindings({ [person]: 'user:' + person })],
    ['a binding to a name of 81 characters', ['start 7'], bindings({ [person]: 'a'.repeat(81) })],
    ['a binding to a number', ['start 7'], bindings({ [person]: 7 })],
    ['the demo without a secret', ['start 8'], { ...good, PINLER_DEMO: 'true' }],
    ['the demo with a secret of 31 characters', ['start 8'], { ...good, PINLER_DEMO: 'true', PINLER_DEMO_SECRET: 'd'.repeat(31) }],
    ['the demo with a secret of 32 characters', ['start 8'], { ...good, PINLER_DEMO: 'true', PINLER_DEMO_SECRET: 'd'.repeat(32) }],
    ['the demo switched on in capitals', ['start 8'], { ...good, PINLER_DEMO: 'TRUE' }],
    ...['0', '1', '720', '721', '1.5', 'abc', '', ' 24 ', '1e2'].map((hours) => [
      'demo reset hours ' + JSON.stringify(hours), ['start 9'], { ...good, ...demo, PINLER_DEMO_RESET_HOURS: hours },
    ]),
    ...['0', '1', '24', '25', '1.5', '', 'x', '0x10'].map((bits) => [
      'proof bits ' + JSON.stringify(bits), ['start 10'], { ...good, PINLER_ANONYMOUS_PROOF_BITS: bits },
    ]),
    ...['-1', '0', '100000', '100001', '2.5'].map((limit) => [
      'daily limit ' + JSON.stringify(limit), ['start 11'], { ...good, PINLER_ANONYMOUS_DAILY_LIMIT: limit },
    ]),
    ['a wrong sign-in address and wrong operator keys', ['order'], { ...keys({}), PINLER_AUTH_URL: 'http://pinler.example.test' }],
    ['a wrong demo secret and wrong operator keys', ['order'], { PINLER_API_KEYS: '[]', PINLER_DEMO: 'true' }],
    ['wrong bindings and a wrong demo secret', ['order'], { ...bindings('[]'), PINLER_DEMO: 'true' }],
    ['wrong proof bits and wrong operator keys', ['order'], { PINLER_API_KEYS: '[]', PINLER_ANONYMOUS_PROOF_BITS: '0' }],
    ['a sign-in method without a secret and wrong bindings', ['order'], { ...good, ...mail, PINLER_AUTH_URL: 'https://pinler.example.test', PINLER_AUTH_WORKSPACE_BINDINGS: '[]' }],
  ];
}

// The whole old module, with the settings of the case and the database of this run.
async function startOld(parts, db, settings) {
  const { app, common, core, database, browser, access, demo, anonymous } = parts;
  // The database comes later than everything that needs none, as it did when the old server migrated it first, so two
  // wrong settings refuse in the order of a real start.
  const connected = async () => {
    await new Promise((done) => setTimeout(done, 20));
    return { db };
  };
  const providers = Reflect.getMetadata('providers', app.AppModule)
    .map((one) => (one?.provide === database.ResearchDatabase ? { provide: database.ResearchDatabase, useFactory: connected } : one));
  const Whole = class {};
  common.Module({ controllers: Reflect.getMetadata('controllers', app.AppModule), providers })(Whole);
  return withSettings(settings, async () => {
    let started;
    try {
      started = await core.NestFactory.create(Whole, { logger: false, abortOnError: false });
    } catch (error) {
      return { error: error.message };
    }
    const methods = started.get(browser.BrowserAuth).methods;
    const workspaces = started.get(access.TenantGuard).credentials.map((one) => one.tenant);
    const anonymousStarts = started.get(anonymous.AnonymousWorkspaces);
    const output = { methods, operator_workspaces: workspaces, demo: started.get(demo.DemoMode).enabled,
      proof_bits: anonymousStarts.proofBits, daily_limit: anonymousStarts.dailyLimit };
    await started.close();
    return { output };
  });
}

// Row 12 of the start checks lives in the web server: the first sealed key session reads its secret.
async function webSecretCases(parts) {
  const cases = [
    ['a web session secret of 31 characters', { PINLER_WEB_SESSION_SECRET: 'w'.repeat(31) }],
    ['a web session secret of 32 characters', { PINLER_WEB_SESSION_SECRET: 'w'.repeat(32) }],
    ['no web session secret in development', {}],
    ['no web session secret in production', { NODE_ENV: 'production' }],
    ['an empty web session secret in production', { NODE_ENV: 'production', PINLER_WEB_SESSION_SECRET: '' }],
  ];
  const answers = [];
  for (const [name, settings] of cases) {
    const answer = await withSettings(settings, () => {
      try {
        parts.webSession.seal('t'.repeat(40));
        return { output: { sealed: true } };
      } catch (error) {
        return { error: error.message };
      }
    });
    answers.push({ input: [{ name, tags: ['start 12'], settings }], ...answer });
  }
  return answers;
}

function assertCovered(requests, starts) {
  const tags = new Set([...requests, ...starts].flatMap((one) => one.input[0].tags));
  const wanted = [...Array.from({ length: 14 }, (_, at) => 'row ' + (at + 1)), 'demo', 'order', 'header',
    ...Array.from({ length: 12 }, (_, at) => 'start ' + (at + 1))];
  const missing = wanted.filter((tag) => !tags.has(tag));
  if (missing.length) throw new Error('No case for ' + missing.join(', '));
}

function lines(list) {
  return '[\n' + list.map((one) => JSON.stringify(one)).join(',\n') + '\n]';
}

export default async function generate(tools) {
  const parts = await oldParts(tools);
  const book = markBook();
  const seen = { put: null };
  const operations = oldOperations(parts);
  const realNames = [...new Set(['POST /v1/projects/:id/runs', 'POST /v1/projects/:id/estimates', 'POST /v1/projects/:id/briefs',
    'GET /v1/projects/:id/briefs', 'GET /v1/usage', 'POST /v1/projects', 'GET /v1/providers/:providerId/settings',
    'POST /v1/projects/:id/schedules', 'POST /v1/projects/:id/agency-reports', 'GET /v1/projects/:id', 'GET /v1/providers',
    'POST /v1/public-tools/readability', 'PATCH /v1/providers/:providerId/settings', 'PUT /v1/github-connection',
    'POST /v1/projects/:id/content/cms-connections', 'POST /v1/projects/:id/content/webhooks', 'POST /v1/projects/:id/buyer-questions/track',
    'POST /v1/projects/:id/submissions/report/share', 'POST /v1/projects/:id/submissions/badge', 'POST /v1/workspace/invitations',
    'POST /v1/invitations/accept'])];
  const realRoutes = realNames.map((name) => realRoute(parts, operations, name));
  const controllers = probeControllers(parts, seen, realRoutes);
  const routes = describeRoutes(parts, controllers, realRoutes);
  const demoKeys = Object.fromEntries(parts.demo.demoRoles.map((role) => [role.id, parts.demo.demoAccessKey(demoSecret, role.id)]));
  for (const [role, value] of Object.entries(demoKeys)) {
    book.add(value, '<demo-key:' + role + '>');
    book.add(value.slice(1), '<demo-key-without-its-first-character:' + role + '>');
  }
  for (const [name, value] of Object.entries(operatorKeys)) book.add(value, '<operator-key:' + name + '>');
  book.add(authSecret, '<setting:PINLER_AUTH_SECRET>');
  book.add(demoSecret, '<setting:PINLER_DEMO_SECRET>');

  const mailbox = await parts.fixture.testMailbox();
  book.add(mailbox.url, '<mail server of the test>');
  const storage = await withSettings({ PINLER_DATA_DIR: 'memory://' }, () => parts.database.ResearchDatabase.connect());
  const requests = [];
  const starts = [];
  let world;
  try {
    const firstSettings = { PINLER_API_KEYS: JSON.stringify(operatorKeys), ...signIn(mailbox.url) };
    let cases;
    for (const server of ['accounts', 'bound', 'overlap', 'demo', 'keys-only', 'failing-store']) {
      const settings = world ? serverSettings(mailbox.url, world)[server] : firstSettings;
      await withSettings(settings, async () => {
        if (server === 'failing-store') await storage.db.$client.close();
        const probe = await startProbe(parts, storage.db, controllers);
        try {
          if (!world) {
            world = await makeWorld(parts, probe.app, storage, mailbox, book);
            cases = requestCases(world, demoKeys);
          }
          requests.push(...await askServer(probe, seen, cases[server], routes, server));
        } finally {
          await probe.app.close();
        }
      });
      if (server === 'keys-only') {
        for (const [name, tags, settings] of startCases(demoKeys)) {
          starts.push({ input: [{ name, tags, settings }], ...await startOld(parts, storage.db, settings) });
        }
        starts.push(...await webSecretCases(parts));
      }
    }
  } finally {
    await mailbox.close();
  }
  assertCovered(requests, starts);
  const servers = serverSettings(mailbox.url, world);
  servers['failing-store'] = { ...servers['failing-store'], database: 'closed before this server started' };
  const guardAbout = [
    'Each case is one HTTP request, asked of the server named in `server` (its settings in `servers`, people and keys in',
    '`world`) at the made-up route `route` (its marks in `routes`, with `old_operation` where it copies a real old one).',
    '`status` and `body` are the old answer; `put` is what the guard left on the request when it let the request through.',
    '`tags` name the row of US5 of spec 021 a case proves.',
  ].join(' ');
  const guard = '{\n"about": ' + JSON.stringify(guardAbout) +
    ',\n"from": ' + JSON.stringify(['apps/api/src/access.ts', 'apps/api/src/demo.ts', 'apps/api/src/browser-auth.ts',
      'apps/api/src/integration-keys.ts', 'apps/api/src/workspace-members.ts', 'apps/api/src/public-tools.controller.ts']) +
    ',\n"servers": ' + JSON.stringify(servers) +
    ',\n"world": ' + JSON.stringify(worldDescription(world)) +
    ',\n"routes": ' + JSON.stringify(routes) +
    ',\n"cases": ' + lines(requests) + '\n}\n';
  const startAbout = [
    'Each case is the settings of one start, with nothing else set but NODE_ENV=test, and either the sentence the old',
    'server stopped with (`error`) or what it made of the settings (`output`). `tags` name the start check of US2 of spec 021.',
  ].join(' ');
  const start = '{\n"about": ' + JSON.stringify(startAbout) +
    ',\n"from": ' + JSON.stringify(['apps/api/src/access.ts', 'apps/api/src/browser-auth.ts', 'apps/api/src/demo.ts',
      'apps/api/src/anonymous-workspaces.ts', 'apps/web/src/lib/server-session.mjs']) +
    ',\n"cases": ' + lines(starts) + '\n}\n';
  for (const [name, text] of [['guard.json', guard], ['start.json', start]]) {
    const hidden = book.hide(text);
    assertNothingChanges(hidden);
    tools.file(name, hidden);
  }
}
