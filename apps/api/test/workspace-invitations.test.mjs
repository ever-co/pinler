import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash, randomBytes, randomUUID } from 'node:crypto';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { workspaceInvitations } from '../dist/auth-schema.js';
import { testMailbox } from './fixtures/account-identity.mjs';

test('an owner invites people by link, sets their roles and removes them', { timeout: 90_000 }, async t => {
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.PINLER_AUTH_WORKSPACE_BINDINGS;
  const mailbox = await testMailbox();
  t.after(() => mailbox.close());
  const origin = 'http://localhost:14388';
  const suffix = randomUUID();
  const operator = 'pnl_' + randomBytes(32).toString('base64url');
  Object.assign(process.env, { NODE_ENV: 'test', PINLER_API_KEYS: JSON.stringify({ operator }), PINLER_DATA_DIR: 'memory://',
    PINLER_AUTH_URL: origin, PINLER_AUTH_SECRET: randomBytes(40).toString('hex'),
    PINLER_AUTH_SMTP_URL: mailbox.url, PINLER_AUTH_EMAIL_FROM: 'Pinler <local@example.test>',
    PINLER_AUTH_RELAY_SECRET: randomBytes(36).toString('hex') });
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  t.after(() => app.close());
  const api = await app.getUrl();
  const storage = app.get(ResearchDatabase);
  function send(path, method, body, headers = {}) {
    const payload = body === undefined ? undefined : JSON.stringify(body);
    return fetch(api + path, { method, redirect: 'manual', headers: { origin, 'content-type': 'application/json', ...headers }, body: payload });
  }
  let n = 0;
  async function signIn(name) {
    n += 1;
    const email = name + '-' + suffix + '@example.test';
    const ipHeaders = { 'x-pinler-client-ip': '192.0.2.' + n, 'x-pinler-auth-relay': process.env.PINLER_AUTH_RELAY_SECRET };
    assert.equal((await send('/api/auth/sign-in/magic-link', 'POST', { email, callbackURL: '/' }, ipHeaders)).status, 200);
    const result = await send(mailbox.latestPath('/magic-link/verify'), 'GET', undefined, ipHeaders);
    const cookie = result.headers.getSetCookie().find(value => value.startsWith('pinler-id.session_token=')).split(';')[0];
    const authorization = 'PinlerSession ' + cookie.slice(cookie.indexOf('=') + 1);
    const call = (path, method = 'GET', body, workspace) => {
      const headers = { authorization };
      if (workspace !== undefined) headers['x-pinler-workspace'] = workspace;
      return send('/v1/' + path, method, body, headers);
    };
    const { userId, tenant } = await (await call('auth/session')).json();
    return { userId, tenant, email, call };
  }
  async function json(response, status) {
    assert.equal(response.status, status, await response.clone().text());
    return response.json();
  }

  const owner = await signIn('owner');
  const editor = await signIn('editor');
  const viewer = await signIn('viewer');
  const stranger = await signIn('stranger');
  const shared = owner.tenant;

  assert.deepEqual((await json(await owner.call('workspace/members'), 200)).map(row => [row.email, row.role, row.removable]),
    [[owner.email, 'owner', false]]);
  assert.equal((await owner.call('workspace/invitations', 'POST', { role: 'admin' })).status, 400);
  assert.equal((await owner.call('workspace/invitations', 'POST', { role: 'editor', tenant: 'operator' })).status, 400);
  const issued = await owner.call('workspace/invitations', 'POST', { role: 'editor' });
  assert.equal(issued.headers.get('cache-control'), 'no-store');
  const forEditor = await json(issued, 201);
  assert.ok(/^[A-Za-z0-9_-]{43}$/.test(forEditor.token));
  assert.equal(forEditor.invitation.status, 'pending');
  assert.equal(Date.parse(forEditor.invitation.expiresAt) - Date.parse(forEditor.invitation.createdAt), 7 * 86_400_000);
  const [stored] = await storage.db.select().from(workspaceInvitations).where(eq(workspaceInvitations.id, forEditor.invitation.id));
  assert.equal(stored.tokenHash, createHash('sha256').update(forEditor.token).digest('hex'));
  assert.equal(JSON.stringify(stored).includes(forEditor.token), false);
  assert.equal(JSON.stringify(await json(await owner.call('workspace/invitations'), 200)).includes(forEditor.token), false);

  const preview = await json(await editor.call('invitations/preview', 'POST', { token: forEditor.token }), 200);
  assert.deepEqual(preview, { tenant: shared, role: 'editor', expiresAt: forEditor.invitation.expiresAt,
    invitedBy: { name: preview.invitedBy.name, email: owner.email }, ownerName: preview.invitedBy.name, ownerEmail: owner.email });
  assert.equal((await owner.call('invitations/accept', 'POST', { token: forEditor.token })).status, 409);
  assert.deepEqual(await json(await editor.call('invitations/accept', 'POST', { token: forEditor.token }), 200), { tenant: shared, role: 'editor' });
  assert.equal((await stranger.call('invitations/accept', 'POST', { token: forEditor.token })).status, 404);
  assert.equal((await editor.call('invitations/accept', 'POST', { token: 'x'.repeat(43) })).status, 404);
  assert.deepEqual((await json(await editor.call('workspaces'), 200)).map(row => [row.tenant, row.role, row.ownerEmail]),
    [[editor.tenant, 'owner', editor.email], [shared, 'editor', owner.email]]);
  assert.equal((await editor.call('workspace/invitations', 'POST', { role: 'viewer' }, shared)).status, 403);
  assert.equal((await editor.call('workspace/invitations', 'GET', undefined, shared)).status, 403);

  const forViewer = await json(await owner.call('workspace/invitations', 'POST', { role: 'viewer' }), 201);
  await json(await viewer.call('invitations/accept', 'POST', { token: forViewer.token }), 200);
  assert.equal((await editor.call('invitations/accept', 'POST', { token: forViewer.token })).status, 404);
  const revokedLater = await json(await owner.call('workspace/invitations', 'POST', { role: 'viewer' }), 201);
  const revoked = await json(await owner.call('workspace/invitations/' + revokedLater.invitation.id, 'DELETE'), 200);
  assert.equal(revoked.status, 'revoked');
  assert.equal((await stranger.call('invitations/preview', 'POST', { token: revokedLater.token })).status, 404);
  assert.equal((await editor.call('workspace/invitations/' + revokedLater.invitation.id, 'DELETE')).status, 404);
  const expiring = await json(await owner.call('workspace/invitations', 'POST', { role: 'editor' }), 201);
  await storage.db.update(workspaceInvitations).set({ expiresAt: new Date(Date.now() - 1000) })
    .where(eq(workspaceInvitations.id, expiring.invitation.id));
  assert.equal((await stranger.call('invitations/accept', 'POST', { token: expiring.token })).status, 404);
  const statuses = (await json(await owner.call('workspace/invitations'), 200)).map(row => row.status);
  assert.deepEqual(statuses, ['expired', 'revoked', 'accepted', 'accepted']);

  const members = await json(await viewer.call('workspace/members', 'GET', undefined, shared), 200);
  assert.deepEqual(members.map(row => [row.email, row.role, row.removable]),
    [[owner.email, 'owner', false], [editor.email, 'editor', true], [viewer.email, 'viewer', true]]);
  assert.equal((await viewer.call('workspace/members/' + editor.userId, 'DELETE', undefined, shared)).status, 403);
  assert.equal((await editor.call('workspace/members/' + viewer.userId, 'PATCH', { role: 'owner' }, shared)).status, 403);
  assert.equal((await owner.call('workspace/members/' + owner.userId, 'PATCH', { role: 'viewer' })).status, 404);
  assert.equal((await owner.call('workspace/members/' + owner.userId, 'DELETE')).status, 404);
  assert.equal((await owner.call('workspace/members/not*an*id', 'DELETE')).status, 400);
  const promoted = await json(await owner.call('workspace/members/' + viewer.userId, 'PATCH', { role: 'owner' }), 200);
  assert.equal(promoted.role, 'owner');
  const byCoOwner = await json(await viewer.call('workspace/invitations', 'POST', { role: 'viewer' }, shared), 201);
  assert.equal(byCoOwner.invitation.role, 'viewer');
  const coOwnerOffer = await json(await stranger.call('invitations/preview', 'POST', { token: byCoOwner.token }), 200);
  assert.deepEqual([coOwnerOffer.invitedBy.email, coOwnerOffer.ownerEmail], [viewer.email, owner.email]);
  await json(await owner.call('workspace/members/' + viewer.userId, 'PATCH', { role: 'viewer' }), 200);
  assert.deepEqual(await json(await viewer.call('workspace/members/' + viewer.userId, 'DELETE', undefined, shared), 200), { status: true });
  assert.equal((await viewer.call('projects', 'GET', undefined, shared)).status, 403);
  assert.deepEqual(await json(await owner.call('workspace/members/' + editor.userId, 'DELETE'), 200), { status: true });
  assert.equal((await editor.call('projects', 'GET', undefined, shared)).status, 403);
  assert.deepEqual((await json(await editor.call('workspaces'), 200)).map(row => row.tenant), [editor.tenant]);

  const machine = { authorization: 'Bearer ' + operator };
  assert.equal((await send('/v1/workspaces', 'GET', undefined, machine)).status, 403);
  assert.equal((await send('/v1/workspace/invitations', 'POST', { role: 'editor' }, machine)).status, 403);
  assert.equal((await send('/v1/workspace/members', 'GET', undefined, machine)).status, 200);
});
