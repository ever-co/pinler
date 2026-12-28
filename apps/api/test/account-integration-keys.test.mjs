import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash, randomBytes, randomUUID } from 'node:crypto';
import { setTimeout as wait } from 'node:timers/promises';
import { eq } from 'drizzle-orm';
import { Reflector } from '@nestjs/core';
import { createApp } from '../dist/app.js';
import { BrowserAuth } from '../dist/browser-auth.js';
import { ResearchDatabase } from '../dist/database.js';
import { IntegrationKeys } from '../dist/integration-keys.js';
import { TenantGuard } from '../dist/access.js';
import { WorkspaceMembers } from '../dist/workspace-members.js';
import { ResearchController } from '../dist/controller.js';
import { authSession, authUser, integrationKeys } from '../dist/auth-schema.js';
import { testMailbox } from './fixtures/account-identity.mjs';

test('a verified account issues and revokes scoped integration keys for its current workspace', { timeout: 60_000 }, async t => {
  const native = process.env.PINLER_ACCOUNT_TEST_DATABASE_URL;
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  if (native) {
    const url = new URL(native);
    assert.equal(url.hostname, '127.0.0.1'); assert.equal(url.pathname, '/pinler_identity_test');
    process.env.DATABASE_URL = native;
  }
  const mailbox = await testMailbox();
  t.after(() => mailbox.close());
  const origin = 'http://localhost:14386', suffix = randomUUID();
  const operator = 'pnl_' + randomBytes(32).toString('base64url');
  delete process.env.PINLER_AUTH_WORKSPACE_BINDINGS;
  Object.assign(process.env, { NODE_ENV: 'test', PINLER_API_KEYS: JSON.stringify({ operator }), PINLER_DATA_DIR: 'memory://',
    PINLER_AUTH_URL: origin, PINLER_AUTH_SECRET: randomBytes(40).toString('hex'),
    PINLER_AUTH_SMTP_URL: mailbox.url, PINLER_AUTH_EMAIL_FROM: 'Pinler <local@example.test>',
    PINLER_AUTH_RELAY_SECRET: randomBytes(36).toString('hex') });
  const app = await createApp(); await app.listen(0, '127.0.0.1'); t.after(() => app.close());
  const api = await app.getUrl(), storage = app.get(ResearchDatabase);
  function send(path, method, body, headers = {}) {
    return fetch(api + path, { method, redirect: 'manual', headers: { origin, 'content-type': 'application/json', ...headers },
      body: body === undefined ? undefined : JSON.stringify(body) });
  }
  const bearer = (key, path, method = 'GET', body) => send('/v1/' + path, method, body, { authorization: 'Bearer ' + key });
  let n = 0;
  async function signIn(email) {
    const ipHeaders = { 'x-pinler-client-ip': '192.0.2.' + (++n), 'x-pinler-auth-relay': process.env.PINLER_AUTH_RELAY_SECRET };
    assert.equal((await send('/api/auth/sign-in/magic-link', 'POST', { email, callbackURL: '/' }, ipHeaders)).status, 200);
    const result = await send(mailbox.latestPath('/magic-link/verify'), 'GET', undefined, ipHeaders);
    const cookie = result.headers.getSetCookie().find(v => v.startsWith('pinler-id.session_token=')).split(';')[0];
    const session = cookie.slice(cookie.indexOf('=') + 1);
    return { auth: (action, body, headers = {}) => send('/api/auth/' + action, body === undefined ? 'GET' : 'POST', body, { cookie, ...ipHeaders, ...headers }),
      project: (path, method = 'GET', body) => send('/v1/' + path, method, body, { authorization: 'PinlerSession ' + session }),
    };
  }
  const owner = await signIn('owner-' + suffix + '@example.test'), other = await signIn('peer-' + suffix + '@example.test');
  const ownerId = (await (await owner.project('auth/session')).json()).userId;
  const project = await (await owner.project('projects', 'POST', { name: 'Private project', domain: 'example.test' })).json();
  const peerProject = await (await other.project('projects', 'POST', { name: 'Other project', domain: 'other.example.test' })).json();
  const input = { name: '  Works  ', scope: 'read' };
  const create = body => owner.auth('create-integration-key', body);
  for (const invalid of [{ ...input, scope:'admin' }, { ...input, name: '  ' }, { ...input, name: 'a'.repeat(81) }, { ...input, name: 'prefix\0suffix' },
    ...[null, 0, 1.25, 366, '1'].map(expiresInDays => ({ ...input, expiresInDays })), { ...input, tenant: 'operator' }])
    assert.equal((await create(invalid)).status, 400);
  assert.equal((await owner.auth('create-integration-key', input, { origin: 'https://other.example.test' })).status, 403);
  const deniedAdmin = key => send('/api/auth/create-integration-key', 'POST', input, { authorization: 'Bearer ' + key });
  assert.equal((await deniedAdmin(operator)).status, 401);
  const first = await create(input); assert.equal(first.status, 201); assert.equal(first.headers.get('cache-control'), 'no-store');
  const view = await first.json(), allowedFields = ['createdAt','expiresAt','id','name','revokedAt','scope'];
  assert.deepEqual(Object.keys(view).sort(), ['key','record']); assert.deepEqual(Object.keys(view.record).sort(), allowedFields);
  assert.equal(view.record.name, 'Works'); assert.equal(view.record.revokedAt, null);
  assert.equal(Date.parse(view.record.expiresAt) - Date.parse(view.record.createdAt), 90 * 86_400_000);
  assert.ok(/^pnl_[A-Za-z0-9_-]{43}$/.test(view.key));
  const [stored] = await storage.db.select().from(integrationKeys).where(eq(integrationKeys.id, view.record.id));
  assert.equal(stored.digest, createHash('sha256').update(view.key).digest('hex'));
  assert.equal(JSON.stringify(stored).includes(view.key), false);
  const listed = await (await owner.auth('integration-keys')).json();
  assert.deepEqual(listed, [view.record]); assert.deepEqual(await (await other.auth('integration-keys')).json(), []);
  assert.equal((await other.auth('revoke-integration-key', { id: view.record.id })).status, 404);
  assert.equal((await deniedAdmin(view.key)).status, 401);
  assert.equal((await send('/api/auth/integration-keys','GET',undefined,{ authorization:'Bearer ' + view.key })).status,401);
  assert.equal((await send('/api/auth/revoke-integration-key','POST',{ id:view.record.id },{ authorization:'Bearer ' + view.key })).status,401);
  const catalog = await send('/v1/providers', 'GET', undefined, { authorization: 'Bearer ' + view.key, 'x-pinler-integration-scope':'research' });
  assert.equal(catalog.status,200); assert.equal(catalog.headers.get('x-pinler-integration-scope'),'read');
  const machineCatalog = await send('/v1/providers','GET',undefined,{ authorization:'Bearer ' + operator, 'x-pinler-integration-scope':'research' });
  assert.equal(machineCatalog.headers.get('x-pinler-integration-scope'),null);
  assert.equal((await owner.project('providers')).headers.get('x-pinler-integration-scope'),null);
  assert.equal((await bearer(view.key, 'projects/' + project.id)).status, 200);
  assert.equal((await bearer(view.key, 'projects/' + peerProject.id)).status, 404);
  const job = { providerId:'page-audit', capability:'audit', input: { html: '<html><title>Fixture</title></html>' } };
  const base = 'projects/' + project.id;
  assert.equal((await bearer(view.key, base + '/runs', 'POST', job)).status, 403);
  const issued = await create({ name:'Research client', scope:'research', expiresInDays:1 }); assert.equal(issued.status, 201);
  const write = await issued.json(); assert.equal(Date.parse(write.record.expiresAt)-Date.parse(write.record.createdAt), 86_400_000);
  assert.equal((await bearer(write.key,'providers')).headers.get('x-pinler-integration-scope'),'research');
  assert.equal((await bearer(view.key, base + '/estimates', 'POST', job)).status, 403);
  assert.equal((await bearer(write.key, 'projects/' + peerProject.id + '/runs', 'POST', job)).status, 404);
  assert.equal((await bearer(write.key, base + '/estimates', 'POST', job)).status, 201);
  const submitted = await bearer(write.key, base + '/runs', 'POST', job); assert.equal(submitted.status, 202);
  const run = await submitted.json(); let finished;
  for (let attempt=0; attempt<100; attempt++) {
    finished = await (await bearer(view.key, base + '/runs/' + run.id)).json();
    if (['completed','failed'].includes(finished.status)) break;
    await wait(50);
  }
  assert.equal(finished.status, 'completed', finished.error);
  assert.equal((await bearer(view.key, base + '/briefs', 'POST', { runId:run.id })).status, 403);
  assert.equal((await bearer(write.key, base + '/briefs', 'POST', { runId:run.id })).status, 201);
  assert.equal((await bearer(view.key, base + '/briefs')).status, 200);
  for (const [method, path, body] of [['GET','usage'], ['POST','projects',{name:'Unwanted',domain:'test.example'}],
    ['GET','providers/dataforseo/settings'], ['POST',base + '/schedules',{...job,intervalMinutes:60}],
    ['POST',base + '/agency-reports',{title:'Unwanted'}]]) {
    assert.equal((await bearer(write.key, path, method, body)).status, 403, method + ' ' + path);
  }
  assert.equal((await bearer(operator, 'usage')).status, 200);
  await storage.db.update(integrationKeys).set({ expiresAt:new Date(Date.now()-1000) }).where(eq(integrationKeys.id, write.record.id));
  assert.equal((await bearer(write.key, 'projects')).status, 401);
  const service = app.get(IntegrationKeys);
  const operatorConfig = process.env.PINLER_API_KEYS;
  process.env.PINLER_API_KEYS = JSON.stringify({ operator: view.key });
  const overlap = new TenantGuard(app.get(BrowserAuth), service, app.get(Reflector), app.get(WorkspaceMembers));
  process.env.PINLER_API_KEYS = operatorConfig;
  const usageRequest = {
    switchToHttp: () => ({ getRequest: () => ({ headers: { authorization: 'Bearer ' + view.key } }) }),
    getHandler: () => ResearchController.prototype.usageSummary,
  };
  await assert.rejects(overlap.canActivate(usageRequest), error => error.getStatus() === 403);
  process.env.PINLER_AUTH_WORKSPACE_BINDINGS = JSON.stringify({ [ownerId]:'operator' });
  const reassigned = new IntegrationKeys(storage, new BrowserAuth(storage));
  assert.equal((await reassigned.lookup(view.key)).active, false);
  delete process.env.PINLER_AUTH_WORKSPACE_BINDINGS;
  assert.equal((await service.lookup(view.key)).active, true);
  await storage.db.update(authUser).set({ emailVerified:false }).where(eq(authUser.id, ownerId));
  assert.equal((await bearer(view.key,'projects')).status, 401);
  await storage.db.update(authUser).set({ emailVerified:true }).where(eq(authUser.id, ownerId));
  for (let i=0; i<2; i++) {
    const revoked = await owner.auth('revoke-integration-key',{ id:view.record.id });
    assert.equal(revoked.status,200); assert.deepEqual(await revoked.json(),{ status:true });
  }
  assert.equal((await bearer(view.key,'providers')).status,401);
  await assert.rejects(overlap.canActivate(usageRequest), error => error.getStatus() === 401);
  const after = await (await owner.auth('integration-keys')).json();
  assert.ok(after.find(row=>row.id===view.record.id).revokedAt);
  await storage.db.update(authSession).set({ createdAt:new Date(Date.now()-16*60_000) }).where(eq(authSession.userId, ownerId));
  assert.equal((await owner.auth('integration-keys')).status,200);
  for(const denied of [await create(input), await owner.auth('revoke-integration-key',{id:write.record.id})]) {
    assert.equal(denied.status,403);assert.equal((await denied.json()).code,'SESSION_NOT_FRESH');
  }
});
