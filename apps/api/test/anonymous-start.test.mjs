import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash, randomBytes } from 'node:crypto';
import { getTableConfig } from 'drizzle-orm/pg-core';
import { eq, sql } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { testIssuer, testMailbox } from './fixtures/account-identity.mjs';
import { ResearchDatabase } from '../dist/database.js';
import { AnonymousWorkspaces, leadingZeroBits, networkOf, projectDataTables } from '../dist/anonymous-workspaces.js';
import * as schema from '../dist/schema.js';

function solve({ challenge, bits }) {
  for (let counter = 0; ; counter++) {
    const proof = counter.toString(36);
    if (leadingZeroBits(createHash('sha256').update(challenge + ':' + proof).digest()) >= bits) return proof;
  }
}

function browser(api, publicUrl, ip) {
  const cookies = new Map();
  const raw = [];
  async function auth(path, body, overrides = {}) {
    const headers = { 'content-type': 'application/json', origin: publicUrl, 'x-pinler-client-ip': ip,
      'x-pinler-auth-relay': process.env.PINLER_AUTH_RELAY_SECRET,
      cookie: [...cookies].map(([key, value]) => key + '=' + value).join('; '), ...overrides };
    const response = await fetch(api + path, { method: body === undefined ? 'GET' : 'POST', headers,
      redirect: 'manual', body: body === undefined ? undefined : JSON.stringify(body) });
    for (const value of response.headers.getSetCookie()) {
      raw.push(value);
      const first = value.split(';')[0], separator = first.indexOf('=');
      cookies.set(first.slice(0, separator), first.slice(separator + 1));
    }
    return response;
  }
  const session = () => cookies.get('pinler-id.session_token');
  const call = (path, method = 'GET', body) => fetch(api + '/v1/' + path, { method,
    headers: { authorization: 'PinlerSession ' + session(), 'content-type': 'application/json' },
    body: body && JSON.stringify(body) });
  async function start() {
    const challenge = await (await auth('/api/auth/anonymous')).json();
    return auth('/api/auth/anonymous', { challenge: challenge.challenge, proof: solve(challenge) });
  }
  return { auth, call, session, start, raw, cookies };
}

test('counts leading zero bits of a digest', () => {
  assert.equal(leadingZeroBits(Buffer.from([0x00, 0x00, 0xff])), 16);
  assert.equal(leadingZeroBits(Buffer.from([0x0f, 0xff])), 4);
  assert.equal(leadingZeroBits(Buffer.from([0x80])), 0);
  assert.equal(leadingZeroBits(Buffer.from([0x00, 0x01])), 15);
});

test('addresses in one IPv6 /64 count as one network', () => {
  assert.equal(networkOf('2001:0db8:0001:0002:ffff:ffff:ffff:fffe'), networkOf('2001:db8:1:2::1'));
  assert.notEqual(networkOf('2001:db8:1:3::1'), networkOf('2001:db8:1:2::1'));
  assert.equal(networkOf('fe80::1%eth0'), networkOf('fe80::2'));
  assert.equal(networkOf('::ffff:192.0.2.1'), '192.0.2.1');
  assert.notEqual(networkOf('192.0.2.1'), networkOf('192.0.2.2'));
});

test('every table holding project data is removed with an expired visitor workspace', () => {
  const tables = Object.values(schema).filter(value => {
    try { return Boolean(getTableConfig(value).name); } catch { return false; }
  });
  const removed = new Set(projectDataTables.map(table => getTableConfig(table).name));
  const dependents = new Set(['projects']);
  for (let grew = true; grew;) {
    grew = false;
    for (const table of tables) {
      const config = getTableConfig(table);
      const parents = config.foreignKeys.map(key => getTableConfig(key.reference().foreignTable).name);
      if (!dependents.has(config.name) && parents.some(parent => dependents.has(parent))) {
        dependents.add(config.name);
        grew = true;
      }
    }
  }
  assert.deepEqual([...dependents].filter(name => !removed.has(name)), []);
});

test('a visitor starts without an account, stays within limits and keeps the work after Ever ID sign-in', { timeout: 90000 }, async t => {
  const issuer = await testIssuer();
  t.after(() => issuer.close());
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  // Only an explicitly designated acceptance database may replace the in-memory test database.
  if (process.env.PINLER_TEST_DATABASE_URL) process.env.DATABASE_URL = process.env.PINLER_TEST_DATABASE_URL;
  const publicUrl = 'http://localhost:14391';
  Object.assign(process.env, {
    NODE_ENV: 'test', PINLER_API_KEYS: JSON.stringify({ operator: randomBytes(36).toString('base64url') }),
    PINLER_DATA_DIR: 'memory://', PINLER_AUTH_URL: publicUrl, PINLER_AUTH_SECRET: randomBytes(40).toString('base64url'),
    PINLER_EVER_ID_ISSUER: issuer.origin, PINLER_EVER_ID_CLIENT_ID: 'pinler', PINLER_EVER_ID_CLIENT_SECRET: 'fixture-client-secret',
    PINLER_AUTH_RELAY_SECRET: randomBytes(36).toString('hex'), PINLER_ANONYMOUS_PROOF_BITS: '6',
    SEARCHAPI_API_KEY: 'fixture-operator-only',
  });
  delete process.env.PINLER_AUTH_SMTP_URL;
  delete process.env.PINLER_ANONYMOUS_START;
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  t.after(() => app.close());
  const api = await app.getUrl();
  const db = app.get(ResearchDatabase).db;
  const client = ip => browser(api, publicUrl, ip);


  const visitor = client('198.51.100.1');
  const challenge = await (await visitor.auth('/api/auth/anonymous')).json();
  assert.equal(challenge.bits, 6);
  const proof = solve(challenge);
  assert.equal((await visitor.auth('/api/auth/anonymous', { challenge: challenge.challenge, proof }, { origin: 'https://elsewhere.example' })).status, 403);
  assert.equal((await visitor.auth('/api/auth/anonymous', { challenge: challenge.challenge, proof: 'zz-not-a-proof' })).status, 400);
  const forged = challenge.challenge.replace(/\.[^.]+$/, '.' + 'A'.repeat(43));
  assert.equal((await visitor.auth('/api/auth/anonymous', { challenge: forged, proof })).status, 400);
  const started = await visitor.auth('/api/auth/anonymous', { challenge: challenge.challenge, proof });
  assert.equal(started.status, 201, await started.clone().text());
  const lifetime = Number(/Max-Age=(\d+)/i.exec(visitor.raw.find(cookie => cookie.startsWith('pinler-id.session_token=')))[1]);
  assert.ok(lifetime > 6 * 24 * 3600 && lifetime <= 7 * 24 * 3600, 'the cookie lasts as long as the workspace');
  const replay = client('198.51.100.2');
  assert.equal((await replay.auth('/api/auth/anonymous', { challenge: challenge.challenge, proof })).status, 400);
  assert.deepEqual(await (await visitor.start()).json(), { status: 'existing' });

  const member = await (await visitor.call('auth/session')).json();
  assert.equal(member.anonymous, true);
  assert.equal(member.tenant, 'user:' + member.userId);
  assert.ok(new Date(member.expiresAt).getTime() > Date.now() + 6 * 24 * 3600 * 1000);
  assert.equal((await (await visitor.call('providers')).json()).find(p => p.id === 'searchapi').configured, false);

  const project = await (await visitor.call('projects', 'POST', { name: 'Visitor project', domain: 'example.test' })).json();
  for (let used = 0; used < 30; used++) await fetch(api + '/v1/public-tools/outline?url=http://10.0.0.1/');
  assert.equal((await visitor.call('public-tools/outline?url=http://10.0.0.1/')).status, 429,
    'a visitor shares the free tool allowance of their network');
  const refusedProvider = await visitor.call('providers/searchapi/settings', 'PATCH', { credentials: { apiKey: 'visitor-key' } });
  assert.equal(refusedProvider.status, 403);
  assert.deepEqual(await refusedProvider.json(), { code: 'ACCOUNT_REQUIRED', message: 'Sign up to connect a provider.' });
  const content = 'projects/' + project.id + '/content/';
  const accountOnly = [
    ['github-connection', 'PUT', 'connect a provider'],
    [content + 'cms-connections', 'POST', 'connect a provider'],
    [content + 'webhooks', 'POST', 'send articles to a webhook'],
    ['projects/' + project.id + '/buyer-questions/track', 'POST', 'schedule recurring research'],
    ['projects/' + project.id + '/submissions/report/share', 'POST', 'share the results report'],
    ['projects/' + project.id + '/submissions/badge', 'POST', 'publish a listing badge'],
    ['workspace/invitations', 'POST', 'invite people'],
    ['invitations/accept', 'POST', 'join a workspace'],
  ];
  for (const [path, method, action] of accountOnly) {
    const refused = await visitor.call(path, method, {});
    assert.equal(refused.status, 403, path);
    assert.deepEqual(await refused.json(), { code: 'ACCOUNT_REQUIRED', message: 'Sign up to ' + action + '.' });
  }
  const answer = { providerId: 'answer-evidence', capability: 'answers',
    input: { prompt: 'best research tool', engine: 'Fixture', answer: 'Pinler is cited.' } };
  const refusedSchedule = await visitor.call('projects/' + project.id + '/schedules', 'POST', { ...answer, intervalMinutes: 60 });
  assert.equal(refusedSchedule.status, 403);
  const refusedReport = await visitor.call('projects/' + project.id + '/agency-reports', 'POST', { title: 'Shared report' });
  assert.equal(refusedReport.status, 403);
  const largeAudit = await visitor.call('projects/' + project.id + '/runs', 'POST',
    { providerId: 'page-audit', capability: 'audit', input: { url: 'https://example.test/', maxPages: 11 } });
  assert.equal(largeAudit.status, 403);
  assert.equal((await largeAudit.json()).message, 'Sign up to audit more than 10 pages.');
  const writtenAudit = await visitor.call('projects/' + project.id + '/runs', 'POST',
    { providerId: 'page-audit', capability: 'audit', input: { url: 'https://example.test/', maxPages: ' 50 ' } });
  assert.equal(writtenAudit.status, 403);
  // Requests sent together still stop at the caps.
  const parallelRuns = await Promise.all(Array.from({ length: 12 },
    () => visitor.call('projects/' + project.id + '/runs', 'POST', answer)));
  assert.deepEqual(parallelRuns.map(response => response.status).sort(), [...Array(10).fill(202), 403, 403]);
  const refusedRun = parallelRuns.find(response => response.status === 403);
  assert.equal((await refusedRun.json()).message, 'Sign up to start more than 10 research runs.');
  const parallelProjects = await Promise.all(['More 0', 'More 1', 'More 2', 'More 3']
    .map(name => visitor.call('projects', 'POST', { name, domain: 'example.test' })));
  assert.deepEqual(parallelProjects.map(response => response.status).sort(), [201, 201, 403, 403]);

  const network = client('198.51.100.3');
  for (let attempt = 0; attempt < 3; attempt++) {
    const other = client('198.51.100.3');
    assert.equal((await other.start()).status, 201);
  }
  const limited = await network.start();
  assert.equal(limited.status, 429);
  assert.equal((await limited.json()).code, 'ANONYMOUS_START_LIMIT');
  // One IPv6 /64 is one network, whatever address in it the browser uses.
  for (const address of ['2001:db8:1:2::1', '2001:db8:1:2:a:b:c:d', '2001:db8:1:2:ff::7']) {
    assert.equal((await client(address).start()).status, 201);
  }
  assert.equal((await client('2001:0db8:0001:0002:ffff:ffff:ffff:fffe').start()).status, 429);
  assert.equal((await client('2001:db8:1:3::1').start()).status, 201);

  const response = await visitor.auth('/api/auth/sign-in/social', { provider: 'ever-id', callbackURL: '/', disableRedirect: true });
  assert.equal(response.status, 200, await response.clone().text());
  const callback = issuer.authorize((await response.json()).url, publicUrl, 'visitor-subject', 'visitor@example.test');
  await visitor.auth(callback);
  const account = await (await visitor.call('auth/session')).json();
  assert.notEqual(account.userId, member.userId);
  assert.equal(account.anonymous, undefined);
  const kept = await (await visitor.call('projects')).json();
  assert.equal(kept.length, 3);
  assert.ok(kept.some(p => p.id === project.id));
  assert.equal((await visitor.call('projects/' + project.id + '/runs?limit=50')).status, 200);
  assert.equal((await visitor.call('projects', 'POST', { name: 'Fourth', domain: 'example.test' })).status, 201);
  const [gone] = await db.select().from(schema.authUser).where(eq(schema.authUser.id, member.userId));
  assert.equal(gone, undefined);
  const [owner] = await db.select({ tenant: schema.projects.tenant }).from(schema.projects).where(eq(schema.projects.id, project.id));
  assert.equal(owner.tenant, account.tenant);

  const leaving = client('198.51.100.4');
  assert.equal((await leaving.start()).status, 201);
  const left = await (await leaving.call('auth/session')).json();
  const abandoned = await (await leaving.call('projects', 'POST', { name: 'Abandoned', domain: 'example.test' })).json();
  await leaving.call('projects/' + abandoned.id + '/runs', 'POST', answer);
  const profile = await leaving.call('projects/' + abandoned.id + '/profile', 'PUT', { name: 'Abandoned', kind: 'mcp-server',
    summary: 'Query databases from any client.', description: 'A read-only query server.', license: 'MIT',
    pricing: 'open-source', openSource: true, categories: ['databases'] });
  assert.ok(profile.ok, await profile.clone().text());
  const projectId = abandoned.id;
  const [headline] = await db.insert(schema.contentHeadlines).values({ projectId, headline: 'Query any database',
    slug: 'query-any-database', textKey: 'query any database', origin: 'added', state: 'written' }).returning();
  await db.insert(schema.contentArticles).values({ projectId, headlineId: headline.id, title: 'Query any database',
    slug: 'query-any-database', metaDescription: 'How to query.', markdown: '# Query', language: 'en', origin: 'manual',
    contentHash: 'a'.repeat(64) });
  const [prospect] = await db.insert(schema.mentionProspects).values({ projectId, address: 'https://list.example.com/tools',
    host: 'list.example.com' }).returning();
  const pitch = { projectId, prospectId: prospect.id, kind: 'add-to-list', targetUrl: prospect.address,
    contentHash: 'b'.repeat(64), origin: 'person' };
  const [opening] = await db.insert(schema.mentionPitches).values({ ...pitch, state: 'sent' }).returning();
  const [thread] = await db.insert(schema.outreachThreads).values({ projectId, prospectId: prospect.id,
    openingPitchId: opening.id }).returning();
  await db.insert(schema.mentionPitches).values({ ...pitch, purpose: 'follow-up', threadId: thread.id });
  await db.insert(schema.outreachReplies).values({ projectId, threadId: thread.id, text: 'Thanks, added.',
    receivedAt: new Date(), origin: 'person' });
  await db.insert(schema.submissionCampaigns).values({ projectId, paceCount: 3, pacePer: 'day' });
  await db.insert(schema.submissionCampaignTargets).values({ projectId, destinationId: 'directory:example', position: 1 });
  await db.insert(schema.pressReleases).values({ projectId, kind: 'launch', contentHash: 'a'.repeat(64) });
  await db.update(schema.anonymousWorkspaces).set({ expiresAt: new Date(Date.now() - 1000) })
    .where(eq(schema.anonymousWorkspaces.userId, left.userId));
  await app.get(AnonymousWorkspaces).sweep();
  assert.equal((await leaving.call('auth/session')).status, 401);
  const [removed] = await db.select().from(schema.projects).where(eq(schema.projects.id, abandoned.id));
  assert.equal(removed, undefined);
  const [removedProfile] = await db.select().from(schema.productProfiles).where(eq(schema.productProfiles.projectId, abandoned.id));
  assert.equal(removedProfile, undefined);
  for (const table of [schema.contentArticles, schema.contentHeadlines, schema.outreachReplies, schema.outreachThreads,
    schema.mentionPitches, schema.mentionProspects, schema.submissionCampaignTargets, schema.submissionCampaigns,
    schema.pressReleases]) {
    assert.deepEqual(await db.select().from(table).where(eq(table.projectId, projectId)), [], getTableConfig(table).name);
  }
  const [{ remaining }] = await db.select({ remaining: sql`count(*)`.mapWith(Number) }).from(schema.runs)
    .innerJoin(schema.projects, eq(schema.runs.projectId, schema.projects.id)).where(eq(schema.projects.tenant, account.tenant));
  assert.equal(remaining, 10);
});

test('a revoked session the browser still holds does not cancel the next sign-in', { timeout: 60000 }, async t => {
  const mailbox = await testMailbox();
  t.after(() => mailbox.close());
  delete process.env.DATABASE_URL;
  for (const key of ['PINLER_DB_DRIVER', 'PINLER_EVER_ID_ISSUER', 'PINLER_EVER_ID_CLIENT_ID', 'PINLER_EVER_ID_CLIENT_SECRET'])
    delete process.env[key];
  const publicUrl = 'http://localhost:14392';
  Object.assign(process.env, { NODE_ENV: 'test', PINLER_DATA_DIR: 'memory://', PINLER_AUTH_URL: publicUrl,
    PINLER_AUTH_SECRET: randomBytes(40).toString('base64url'), PINLER_AUTH_RELAY_SECRET: randomBytes(36).toString('hex'),
    PINLER_AUTH_SMTP_URL: mailbox.url, PINLER_AUTH_EMAIL_FROM: 'Pinler <local@example.test>' });
  t.after(() => { delete process.env.PINLER_AUTH_SMTP_URL; delete process.env.PINLER_AUTH_EMAIL_FROM; });
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  t.after(() => app.close());
  const analyst = browser(await app.getUrl(), publicUrl, '198.51.100.9');
  const password = randomBytes(18).toString('base64url');
  const signUp = await analyst.auth('/api/auth/sign-up/email', { name: 'Analyst', email: 'analyst@example.test', password, callbackURL: '/' });
  assert.equal(signUp.status, 200, await signUp.clone().text());
  await analyst.auth(mailbox.latestPath('/verify-email'));
  const revoked = analyst.session();
  assert.ok(revoked);
  assert.equal((await analyst.auth('/api/auth/sign-out', {})).status, 200);
  analyst.cookies.set('pinler-id.session_token', revoked);
  const signIn = await analyst.auth('/api/auth/sign-in/email', { email: 'analyst@example.test', password });
  assert.equal(signIn.status, 200, await signIn.clone().text());
  assert.ok(analyst.session(), 'the new session cookie survives the revoked one');
  assert.notEqual(analyst.session(), revoked);
  assert.equal((await analyst.call('auth/session')).status, 200);
});

test('starting without an account can be switched off', { timeout: 30000 }, async t => {
  delete process.env.DATABASE_URL;
  Object.assign(process.env, { PINLER_DATA_DIR: 'memory://', PINLER_ANONYMOUS_START: 'false' });
  t.after(() => { delete process.env.PINLER_ANONYMOUS_START; });
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  t.after(() => app.close());
  const api = await app.getUrl();
  assert.equal((await fetch(api + '/api/auth/anonymous')).status, 404);
  const refused = await fetch(api + '/api/auth/anonymous', { method: 'POST', headers: { 'content-type': 'application/json',
    origin: process.env.PINLER_AUTH_URL }, body: JSON.stringify({ challenge: 'x', proof: '1' }) });
  assert.equal(refused.status, 404);
});
