// SPDX-License-Identifier: Apache-2.0
// What the old API answers about workspaces: the workspaces of a person, the people of a workspace and their roles, the
// links that invite someone, and the integration keys of an account. One old server, one file per area; each file starts
// from people who have just signed in and nothing else, so it can be replayed alone.
import { oldApi } from '../bench/old-api.mjs';

const operatorKey = 'g25-operator-key-made-up-000000000000000';
const acmeKey = 'g25-acme-research-key-made-up-0000000000';
const password = 'g25 made-up password one';
const day = 86_400_000;
const minute = 60_000;
const second = 1000;
const unknownInvitation = '00000000-0000-4000-8000-000000000000';
const memberFiles = ['apps/api/src/workspace-members.ts', 'apps/api/src/workspace.controller.ts', 'apps/api/src/access.ts'];
const invitationFiles = ['apps/api/src/workspace-invitations.ts', 'apps/api/src/workspace.controller.ts', 'apps/api/src/dto.ts',
  'apps/api/test/workspace-invitations.test.mjs'];
const keyFiles = ['apps/api/src/integration-keys.ts', 'apps/api/src/browser-auth.controller.ts', 'apps/api/src/browser-auth.ts',
  'apps/api/src/access.ts', 'apps/api/test/account-integration-keys.test.mjs'];

function asPerson(person, path, { method = 'GET', body, raw, workspace, headers = {} } = {}) {
  const named = workspace === undefined ? {} : { 'x-pinler-workspace': workspace };
  return { method, path: '/v1/' + path, body, raw, headers: { authorization: person.authorization, ...named, ...headers } };
}

function withKey(key, path, { method = 'GET', body } = {}) {
  return { method, path: '/v1/' + path, body, headers: { authorization: 'Bearer ' + key } };
}

function signInRoute(person, path, { method = 'POST', body, raw, headers = {} } = {}) {
  const cookie = person ? { cookie: person.cookie } : {};
  return { method, path: '/api/auth/' + path, body, raw, headers: { ...cookie, ...headers } };
}

async function invitations(bench) {
  let owner = await bench.person('owner', { email: 'nadia.owner@example.test' });
  const editor = await bench.person('editor', { email: 'zoe.editor@example.test', name: 'Zoë Ångström', password });
  const viewer = await bench.person('viewer', { email: 'hanako.viewer@example.test', name: '山田 花子', password });
  let stranger = await bench.person('stranger', { email: 'tomas.stranger@example.test' });
  const partner = await bench.person('partner', { email: 'priya.partner@example.test' });
  const invite = (name, body, person = owner, workspace) =>
    bench.step(name, asPerson(person, 'workspace/invitations', { method: 'POST', body, workspace }));
  const preview = (name, person, token) => bench.step(name, asPerson(person, 'invitations/preview', { method: 'POST', body: { token } }));
  const accept = (name, person, token) => bench.step(name, asPerson(person, 'invitations/accept', { method: 'POST', body: { token } }));
  const revoke = (name, id, person = owner, workspace) =>
    bench.step(name, asPerson(person, 'workspace/invitations/' + id, { method: 'DELETE', workspace }));
  const list = (name, person = owner, workspace) => bench.step(name, asPerson(person, 'workspace/invitations', { workspace }));

  await list('a new workspace has no invitation');
  await invite('a role that does not exist is refused', { role: 'admin' });
  await invite('a role in capitals is refused', { role: 'Editor' });
  await invite('a body without a role is refused', {});
  await invite('a member the body may not carry is refused', { role: 'editor', tenant: 'operator' });
  await bench.step('a body that is a list is refused', asPerson(owner, 'workspace/invitations', { method: 'POST', raw: '["editor"]' }));
  await bench.step('a body that is no JSON is refused', asPerson(owner, 'workspace/invitations', { method: 'POST', raw: '{"role":' }));
  const forEditor = (await invite('an owner invites an editor', { role: 'editor' })).json;
  const forOwner = (await invite('an owner may invite another owner', { role: 'owner' })).json;
  await list('the list holds no token');
  await preview('a preview without a token is refused', editor, undefined);
  await preview('a token of 42 characters is refused', editor, 'A'.repeat(42));
  await preview('a token with a sign outside the alphabet is refused', editor, 'A'.repeat(42) + '=');
  await preview('an unknown token of 43 characters is no longer valid', editor, 'A'.repeat(43));
  await preview('the editor reads what the link offers', editor, forEditor.token);
  await accept('the owner cannot join their own workspace', owner, forEditor.token);
  await accept('the editor joins', editor, forEditor.token);
  await accept('a used link does not let a second person in', stranger, forEditor.token);
  await preview('a used link cannot be read again', stranger, forEditor.token);
  await accept('a person joins by a link for the role owner', partner, forOwner.token);
  await list('who joined as an owner lists the invitations of the workspace', partner, owner.tenant);
  await bench.step('the editor sees their own workspace first, then the joined one', asPerson(editor, 'workspaces'));
  await invite('an editor cannot invite', { role: 'viewer' }, editor, owner.tenant);
  await list('an editor cannot list the invitations', editor, owner.tenant);
  const forViewer = (await invite('an owner invites a viewer', { role: 'viewer' })).json;
  await accept('the viewer joins', viewer, forViewer.token);
  await invite('a viewer cannot invite', { role: 'viewer' }, viewer, owner.tenant);
  const again = (await invite('an owner invites the editor a second time', { role: 'viewer' })).json;
  await accept('a member cannot join again by another link', editor, again.token);
  await preview('that link is still open', stranger, again.token);
  await revoke('an owner revokes an open link', again.invitation.id);
  bench.later(minute);
  await revoke('revoking it again answers the same', again.invitation.id);
  await preview('a revoked link is no longer valid', stranger, again.token);
  await accept('a revoked link lets nobody in', stranger, again.token);
  await bench.step('nobody joined by the revoked link', asPerson(owner, 'workspace/members'));
  await revoke('revoking a used link changes nothing', forEditor.invitation.id);
  await revoke('an id that is no uuid is refused', 'not-a-uuid');
  await revoke('an unknown id is not found', unknownInvitation);
  await revoke('a link of another workspace is not found', again.invitation.id, stranger);
  await revoke('an editor cannot revoke', forViewer.invitation.id, editor, owner.tenant);
  const closing = (await invite('a link that will be taken one second before its end', { role: 'viewer' })).json;
  bench.later(second);
  const ending = (await invite('a link that will end', { role: 'editor' })).json;
  bench.later(7 * day - 30 * second);
  owner = await bench.again(owner);
  stranger = await bench.again(stranger);
  bench.nextAt(new Date(Date.parse(closing.invitation.expiresAt) - second).toISOString());
  await accept('one second before its end a link lets a person in', stranger, closing.token);
  await bench.step('the person who took it stands among the people', asPerson(owner, 'workspace/members'));
  bench.nextAt(new Date(Date.parse(ending.invitation.expiresAt) - second).toISOString());
  await preview('one second before its end the link is open', stranger, ending.token);
  await preview('at its end the link is no longer valid', stranger, ending.token);
  await accept('one second after its end the link lets nobody in', stranger, ending.token);
  await revoke('an ended link is not revoked', ending.invitation.id);
  await list('the state of every link, newest first');
  await bench.step('no credential', { method: 'POST', path: '/v1/invitations/preview', body: { token: ending.token } });
  await bench.step('an operator key cannot invite', withKey(operatorKey, 'workspace/invitations', { method: 'POST', body: { role: 'editor' } }));
  await bench.step('an operator key cannot list invitations', withKey(operatorKey, 'workspace/invitations'));
  await bench.step('an operator key cannot read a link', withKey(operatorKey, 'invitations/preview', { method: 'POST', body: { token: ending.token } }));
}

async function openLinks(bench) {
  let owner = await bench.person('owner', { email: 'linus.limits@example.test' });
  const invite = (name) => bench.step(name, asPerson(owner, 'workspace/invitations', { method: 'POST', body: { role: 'viewer' } }));
  let first;
  for (let count = 1; count <= 50; count += 1) {
    const made = await invite('open link ' + count + ' of 50');
    first ??= made.json;
  }
  await invite('a 51st open link is refused');
  await bench.step('revoking one makes room', asPerson(owner, 'workspace/invitations/' + first.invitation.id, { method: 'DELETE' }));
  await invite('one more open link');
  await invite('again 50 are open, the next is refused');
  bench.later(7 * day);
  owner = await bench.again(owner);
  await invite('links that ended count no more');
  for (let count = 2; count <= 50; count += 1) await invite('after the end, open link ' + count);
  await bench.step('the list shows the newest 100 of 101', asPerson(owner, 'workspace/invitations'));
  await invite('the 50 open links are a limit again');
}

async function members(bench) {
  const owner = await bench.person('owner', { email: 'amira.owner@example.test' });
  const editor = await bench.person('editor', { email: 'elodie.editor@example.test', name: 'Élodie Durand', password });
  const viewer = await bench.person('viewer', { email: 'oleg.viewer@example.test', name: 'Олег Петров', password });
  const guest = await bench.person('guest', { email: 'kofi.guest@example.test', name: 'Kofi Mensah', password });
  const bound = await bench.person('bound', { email: 'bianca.bound@example.test' });
  const shared = owner.tenant;
  const join = async (name, person, role) => {
    const link = (await bench.step(name + ': the link', asPerson(owner, 'workspace/invitations', { method: 'POST', body: { role } }))).json;
    await bench.step(name, asPerson(person, 'invitations/accept', { method: 'POST', body: { token: link.token } }));
  };
  const people = (name, person, workspace) => bench.step(name, asPerson(person, 'workspace/members', { workspace }));
  const role = (name, person, id, body, workspace) =>
    bench.step(name, asPerson(person, 'workspace/members/' + id, { method: 'PATCH', body, workspace }));
  const remove = (name, person, id, workspace) =>
    bench.step(name, asPerson(person, 'workspace/members/' + id, { method: 'DELETE', workspace }));

  await bench.step('a new person has their own workspace only', asPerson(owner, 'workspaces'));
  await people('the people of a new workspace: its owner, without a date, not removable', owner);
  await people('a workspace header that is no name of a workspace', owner, 'Not A Workspace');
  await people('a workspace header of a workspace the person is not in', guest, shared);
  await people('naming the own workspace is the same as naming none', owner, shared);
  await join('the editor joins', editor, 'editor');
  await join('the viewer joins', viewer, 'viewer');
  await people('the owner first, then the people in the order they joined', viewer, shared);
  await bench.step('the editor lists their workspaces with the name of each owner', asPerson(editor, 'workspaces'));
  await role('a viewer cannot change a role', viewer, editor.userId, { role: 'viewer' }, shared);
  await role('an editor cannot change a role', editor, viewer.userId, { role: 'owner' }, shared);
  await role('a role that does not exist', owner, viewer.userId, { role: 'admin' });
  await role('a role change without a role', owner, viewer.userId, {});
  await role('the owner of a personal workspace has no role to change', owner, owner.userId, { role: 'viewer' });
  await role('a member id that is no id', owner, 'not*an*id', { role: 'viewer' });
  await role('a member id of 15 characters', owner, 'a'.repeat(15), { role: 'viewer' });
  await role('a member id of 16 characters that names nobody', owner, 'a'.repeat(16), { role: 'viewer' });
  await role('a member id of 64 characters that names nobody', owner, 'a'.repeat(64), { role: 'viewer' });
  await role('a member id of 65 characters', owner, 'a'.repeat(65), { role: 'viewer' });
  await role('a person who is not a member', owner, guest.userId, { role: 'viewer' });
  await role('the owner makes the viewer an owner', owner, viewer.userId, { role: 'owner' });
  const byCoOwner = (await bench.step('a second owner invites',
    asPerson(viewer, 'workspace/invitations', { method: 'POST', body: { role: 'viewer' }, workspace: shared }))).json;
  await bench.step('the link names who invited and who owns the workspace',
    asPerson(guest, 'invitations/preview', { method: 'POST', body: { token: byCoOwner.token } }));
  await role('the second owner is made a viewer again', owner, viewer.userId, { role: 'viewer' });
  await remove('a viewer cannot remove someone else', viewer, editor.userId, shared);
  await remove('an editor cannot remove someone else', editor, viewer.userId, shared);
  await remove('a viewer leaves', viewer, viewer.userId, shared);
  await people('after leaving the workspace is closed to them', viewer, shared);
  await remove('leaving twice', viewer, viewer.userId, shared);
  await remove('the owner removes the editor', owner, editor.userId);
  await remove('removing the editor again', owner, editor.userId);
  await remove('the owner of a personal workspace cannot leave it', owner, owner.userId);
  await bench.step('after the removal the editor has their own workspace only', asPerson(editor, 'workspaces'));
  await bench.step('no credential', { path: '/v1/workspace/members' });
  await bench.step('an operator key reads the people of its workspace', withKey(operatorKey, 'workspace/members'));
  await bench.step('an operator key has no workspaces of a person', withKey(operatorKey, 'workspaces'));
  await bench.step('an operator key cannot change a role', withKey(operatorKey, 'workspace/members/' + guest.userId,
    { method: 'PATCH', body: { role: 'viewer' } }));
  await bench.step('an operator key cannot remove anyone', withKey(operatorKey, 'workspace/members/' + guest.userId, { method: 'DELETE' }));

  const { BrowserAuth } = await bench.old('apps/api/dist/browser-auth.js');
  const auth = bench.app.get(BrowserAuth);
  await bench.change('PINLER_AUTH_WORKSPACE_BINDINGS gives <person:bound> the workspace acme-research of the operator', () => {
    auth.config.bindings.set(bound.userId, 'acme-research');
  });
  const asBound = { ...bound, tenant: 'acme-research' };
  await bench.step('a bound person has the operator workspace as their own, without an owner name', asPerson(asBound, 'workspaces'));
  await people('the bound owner is missing from the people of the operator workspace', asBound);
  const link = (await bench.step('the bound owner invites',
    asPerson(asBound, 'workspace/invitations', { method: 'POST', body: { role: 'editor' } }))).json;
  await bench.step('a guest joins the operator workspace', asPerson(guest, 'invitations/accept', { method: 'POST', body: { token: link.token } }));
  await people('only the guest stands in the list', asBound);
  await bench.step('the guest lists their workspaces: the operator workspace has no owner name', asPerson(guest, 'workspaces'));
  await bench.step('the key of the operator workspace reads its people', withKey(acmeKey, 'workspace/members'));
  await remove('the bound owner cannot leave', asBound, bound.userId);
  await remove('the guest leaves the operator workspace', guest, guest.userId, 'acme-research');
  await bench.change('PINLER_AUTH_WORKSPACE_BINDINGS no longer names <person:bound>', () => {
    auth.config.bindings.delete(bound.userId);
  });
  await bench.step('without the binding the personal workspace is back', asPerson(bound, 'workspaces'));
}

async function keys(bench) {
  const owner = await bench.person('owner', { email: 'keya.owner@example.test' });
  const peer = await bench.person('peer', { email: 'piet.peer@example.test' });
  const create = (name, body, headers) => bench.step(name, signInRoute(owner, 'create-integration-key', { body, headers }));
  const revoke = (name, body, person = owner) => bench.step(name, signInRoute(person, 'revoke-integration-key', { body }));
  const list = (name, person = owner, headers) => bench.step(name, signInRoute(person, 'integration-keys', { method: 'GET', headers }));
  const valid = { name: '  Works  ', scope: 'read' };

  await list('no session', null);
  await list('a session in the authorization header is no cookie', null, { authorization: owner.authorization });
  await list('a new account has no key');
  await create('a scope that does not exist', { ...valid, scope: 'admin' });
  await create('a scope in capitals', { ...valid, scope: 'READ' });
  await create('no scope', { name: 'Works' });
  await create('no name', { scope: 'read' });
  await create('an empty name', { ...valid, name: '' });
  await create('a name of spaces only', { ...valid, name: '   ' });
  await create('a name that is a number', { ...valid, name: 42 });
  await create('a name of 81 characters', { ...valid, name: 'k'.repeat(81) });
  await create('a name with a zero character', { ...valid, name: 'prefix\0suffix' });
  await create('81 characters of a script outside Latin', { ...valid, name: '鍵'.repeat(81) });
  await create('41 pictures that are two units each', { ...valid, name: '😀'.repeat(41) });
  await create('41 letters with a separate accent each', { ...valid, name: 'é'.repeat(41) });
  for (const days of [null, 0, -1, 1.25, 366, '1', '90', true]) {
    await create('a number of days ' + JSON.stringify(days) + ' is refused', { ...valid, expiresInDays: days });
  }
  await create('a member the body may not carry', { ...valid, tenant: 'operator' });
  await bench.step('a body that is a list is refused', signInRoute(owner, 'create-integration-key', { raw: '[]' }));
  await bench.step('a body that is no JSON is refused', signInRoute(owner, 'create-integration-key', { raw: '{"name":' }));
  await bench.step('a body sent as text is refused', signInRoute(owner, 'create-integration-key',
    { raw: JSON.stringify(valid), headers: { 'content-type': 'text/plain' } }));
  const atLimit = 'k'.repeat(16_384 - JSON.stringify({ name: '', scope: 'read' }).length);
  await create('a body of 16,384 bytes is read, and its name is too long', { name: atLimit, scope: 'read' });
  await create('a body of 16,385 bytes is refused', { name: atLimit + 'k', scope: 'read' });
  await create('a page of another site', valid, { origin: 'https://other.example.test' });
  await create('no origin', valid, { origin: undefined });
  await bench.step('an operator key cannot make a key', { method: 'POST', path: '/api/auth/create-integration-key', body: valid,
    headers: { authorization: 'Bearer ' + operatorKey } });
  const works = (await create('a read key for 90 days, its name trimmed', valid)).json;
  const research = (await create('a research key of one character for one day', { name: 'a', scope: 'research', expiresInDays: 1 })).json;
  await create('80 characters for 365 days', { name: 'k'.repeat(80), scope: 'read', expiresInDays: 365 });
  await create('80 characters between spaces', { name: ' ' + 'k'.repeat(80) + ' ', scope: 'read', expiresInDays: 30 });
  await create('80 characters of a script outside Latin', { name: '鍵'.repeat(80), scope: 'read' });
  await create('40 pictures that are two units each', { name: '😀'.repeat(40), scope: 'read' });
  await create('40 letters with a separate accent each', { name: 'é'.repeat(40), scope: 'read' });
  await create('spaces of other kinds around the name', { name: ' ﻿ Name 　', scope: 'read' });
  await create('a line break inside the name', { name: 'first\nsecond', scope: 'read' });
  await create('a sign the trim of the old code keeps', { name: '\u0085Name\u0085', scope: 'read' });
  await list('the keys, newest first');
  await list('the peer sees none of them', peer);
  await bench.step('a read key reads the people of its workspace', withKey(works.key, 'workspace/members'));
  await bench.step('a research key reads them too', withKey(research.key, 'workspace/members'));
  await bench.step('a key cannot change a role', withKey(works.key, 'workspace/members/' + peer.userId,
    { method: 'PATCH', body: { role: 'viewer' } }));
  await bench.step('a key cannot list workspaces', withKey(works.key, 'workspaces'));
  await bench.step('a key cannot list keys', { method: 'GET', path: '/api/auth/integration-keys', headers: { authorization: 'Bearer ' + works.key } });
  await bench.step('a key cannot make a key', { method: 'POST', path: '/api/auth/create-integration-key', body: valid,
    headers: { authorization: 'Bearer ' + works.key } });
  await bench.step('a key that names no account', withKey('pnl_' + 'Ab1'.repeat(14) + 'c', 'workspace/members'));
  await revoke('no id', {});
  await revoke('an id that is no uuid', { id: 'not-a-uuid' });
  await revoke('an id that is a uuid of version 1', { id: '00000000-0000-1000-8000-000000000000' });
  await revoke('an id that is a uuid of version 7', { id: '01890a5d-ac96-774b-bcce-b302099a8057' });
  const spare = (await create('a key to revoke by its id in capitals', { name: 'Spare', scope: 'read' })).json;
  const capitals = spare.record.id.toUpperCase();
  bench.name(capitals, 'the id of the spare key in capitals');
  await revoke('an id in capitals revokes the key', { id: capitals });
  await revoke('an unknown id', { id: unknownInvitation });
  await revoke('a member the body may not carry', { id: works.record.id, name: 'Works' });
  await revoke('a key of another person is not found', { id: works.record.id }, peer);
  const { BrowserAuth } = await bench.old('apps/api/dist/browser-auth.js');
  const auth = bench.app.get(BrowserAuth);
  await bench.change('PINLER_AUTH_WORKSPACE_BINDINGS gives <person:owner> the workspace operator', () => {
    auth.config.bindings.set(owner.userId, 'operator');
  });
  await bench.step('a key of a workspace that is no longer the own one does not open it', withKey(works.key, 'workspace/members'));
  await bench.change('PINLER_AUTH_WORKSPACE_BINDINGS no longer names <person:owner>', () => {
    auth.config.bindings.delete(owner.userId);
  });
  await bench.step('with the own workspace back the key works again', withKey(works.key, 'workspace/members'));
  await revoke('the owner revokes a key', { id: works.record.id });
  bench.later(minute);
  await revoke('a second revocation answers the same and keeps the first date', { id: works.record.id });
  await list('the list shows the date of the first revocation');
  await bench.step('a revoked key opens nothing', withKey(works.key, 'workspace/members'));
  bench.nextAt(new Date(Date.parse(owner.sessionAt) + 15 * minute - second).toISOString());
  await create('a session of 14 minutes 59 seconds may make a key', { name: 'Fresh', scope: 'read' });
  await create('a session of 15 minutes may not', { name: 'Stale', scope: 'read' });
  await revoke('nor revoke one', { id: research.record.id });
  await list('but it may list the keys');
  bench.nextAt(new Date(Date.parse(research.record.expiresAt) - second).toISOString());
  await bench.step('one second before its end a key works', withKey(research.key, 'workspace/members'));
  await bench.step('at its end it opens nothing', withKey(research.key, 'workspace/members'));
}

export default async function generate(tools) {
  const settings = { PINLER_API_KEYS: JSON.stringify({ operator: operatorKey, 'acme-research': acmeKey }) };
  const bench = await oldApi(tools, { settings });
  try {
    await invitations(bench);
    tools.file('invitations.json', bench.file({ from: invitationFiles }));
    await openLinks(bench);
    tools.file('open-links.json', bench.file({ from: invitationFiles }));
    await members(bench);
    tools.file('members.json', bench.file({ from: memberFiles }));
    await keys(bench);
    tools.file('integration-keys.json', bench.file({ from: keyFiles }));
  } finally {
    await bench.close();
  }
}
