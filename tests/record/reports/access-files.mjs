// SPDX-License-Identifier: Apache-2.0
// T1031: makes the callers in the old app, asks every operation as each of them, and writes `operations.json` (what the
// old controllers declare) and `access.json` (what each caller is answered).
import { authUrl, Names, operations, resetTarget, storeTarget, target } from './access.mjs';

const controllerFiles = [['apps/api/dist/audit-history.controller.js', ['AuditHistoryController', 'AuditCampaignController']],
  ['apps/api/dist/project-reports.controller.js', ['ProjectReportsController']],
  ['apps/api/dist/agency-reports.controller.js', ['AgencyReportsController', 'SharedAgencyController']]];
const methods = ['GET', 'POST', 'PUT', 'DELETE', 'PATCH', 'ALL', 'OPTIONS', 'HEAD'];

// What each old handler declares: its route, its guard and the marks the guard reads.
async function declaredOperations(tools) {
  const core = tools.oldPackage('apps/api', '@nestjs/core');
  const access = await tools.old('apps/api/dist/access.js');
  const reflector = new core.Reflector();
  const rows = [];
  for (const [file, names] of controllerFiles) {
    const module = await tools.old(file);
    for (const name of names) {
      const Controller = module[name];
      const guards = (Reflect.getMetadata('__guards__', Controller) ?? []).map((guard) => guard.name);
      for (const method of Object.getOwnPropertyNames(Controller.prototype)) {
        const handler = Controller.prototype[method];
        const path = Reflect.getMetadata('path', handler);
        if (path === undefined || method === 'constructor') continue;
        const headers = (Reflect.getMetadata('__headers__', handler) ?? []).map((header) => header.name + ': ' + header.value);
        rows.push({ controller: name, handler: method, method: methods[Reflect.getMetadata('method', handler)],
          path: '/' + Reflect.getMetadata('path', Controller) + (path === '/' ? '' : '/' + path), guards, headers,
          integrationAccess: reflector.get(access.IntegrationAccess, handler) ?? null,
          accountRequired: reflector.getAllAndOverride(access.AccountRequired, [handler, Controller]) ?? null,
          openToViewers: reflector.get(access.OpenToViewers, handler) ?? null, ownersOnly: reflector.get(access.OwnersOnly, handler) ?? null,
          status: Reflect.getMetadata('__httpCode__', handler) ?? null });
      }
    }
  }
  return rows;
}

async function makePeople(tools, session, mailbox, names) {
  const { BrowserAuth } = await tools.old('apps/api/dist/browser-auth.js');
  const { IntegrationKeys } = await tools.old('apps/api/dist/integration-keys.js');
  const browser = session.app.get(BrowserAuth);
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
  const remember = async (name, token) => {
    const member = await browser.member(token);
    people[name] = { session: token, userId: member.userId, tenant: member.tenant };
    names.learnAs(token, '<session:' + name + '>');
    names.learnAs(member.tenant, '<workspace:' + name + '>');
  };
  for (const name of ['owner', 'editor', 'viewer']) {
    const asked = await call('/api/auth/sign-in/magic-link', { method: 'POST', body: JSON.stringify({ email: name + '@example.test', callbackURL: '/' }) });
    if (asked.status !== 200) throw new Error('The old sign-in refused a mail link: ' + asked.status);
    await remember(name, sessionOf(await call(mailbox.latestPath('/magic-link/verify'))));
  }
  await remember('visitor', sessionOf(await call('/api/auth/sign-in/anonymous', { method: 'POST', body: '{}' })));
  const { owner, editor, viewer } = people;
  await session.raw.query("insert into workspace_members (tenant, user_id, role, invited_by) values ($1, $2, 'editor', $4), ($1, $3, 'viewer', $4)",
    [owner.tenant, editor.userId, viewer.userId, owner.userId]);
  const keys = session.app.get(IntegrationKeys);
  for (const scope of ['read', 'research']) {
    const made = await keys.create(owner.userId, { name: 'Key ' + scope, scope });
    people['key ' + scope] = { key: made.key };
    names.learnAs(made.key, '<integration-key:' + scope + '>');
  }
  return people;
}

function callers(people, demoKey) {
  const session = (name, workspace) => ({ authorization: 'PinlerSession ' + people[name].session,
    ...(workspace ? { headers: { 'x-pinler-workspace': workspace } } : {}) });
  const bearer = (key) => ({ authorization: 'Bearer ' + key });
  const owner = people.owner.tenant;
  return [
    ['owner', session('owner'), 'person'], ['member', session('editor', owner), 'person'], ['viewer', session('viewer', owner), 'person'],
    ['integration key with the scope read', bearer(people['key read'].key), 'person'],
    ['integration key with the scope research', bearer(people['key research'].key), 'person'],
    ['operator key', { as: 'alpha' }, 'operator'],
    ['demo role marketing lead', bearer(demoKey('marketing-lead')), 'demo-marketing-lead'],
    ['demo role agency strategist', bearer(demoKey('agency-strategist')), 'demo-agency-strategist'],
    ['demo role founder', bearer(demoKey('founder')), 'demo-founder'],
    ['visitor without an account', session('visitor'), 'visitor'],
    ['operator key of another workspace', { as: 'beta' }, 'person'],
    ['a person who names a workspace not joined', session('owner', 'alpha'), 'operator'],
    ['the session scheme in small letters', { authorization: 'pinlersession ' + people.owner.session }, 'person'],
    ['no credential', {}, 'person'],
    ['a stranger with the link', 'link', 'person'],
  ];
}

// A project id, a report id or an approval id that is no id or that nobody has, and bodies with a member too many.
function wrongCases(t) {
  const unknown = '00000000-0000-4000-8000-000000000027';
  const cases = [];
  for (const [operation, method, path, query, body] of operations(t)) {
    for (const [label, value] of [['no id', 'not-an-id'], ['an unknown id', unknown]]) {
      for (const [kind, id] of [['project', t.projectId], ['report', t.reportId], ['approval', t.approvalId], ['audit', t.currentId]]) {
        if (!path.includes(id)) continue;
        cases.push([operation + ': ' + label + ' for the ' + kind, method, path.replace(id, value), query?.replace(id, value), body]);
      }
    }
    if (body) cases.push([operation + ': a member too many', method, path, query, { ...body, extra: true }]);
  }
  return cases;
}

export async function accessFiles(tools, session, mailbox) {
  const names = new Names();
  tools.file('operations.json', JSON.stringify({ from: controllerFiles.map(([file]) => file.replace('dist', 'src').replace('.js', '.ts')),
    operations: await declaredOperations(tools) }, null, 1) + '\n');
  const people = await makePeople(tools, session, mailbox, names);
  const { demoAccessKey, demoRoles } = await tools.old('apps/api/dist/demo.js');
  const demoKey = (role) => demoAccessKey('made-up-demo-secret-of-the-golden-files-of-027', role);
  const targets = { person: target('person', people.owner.tenant), operator: target('operator', 'alpha'),
    visitor: target('visitor', people.visitor.tenant) };
  for (const role of demoRoles) targets[role.tenant] = target(role.tenant, role.tenant);
  for (const item of Object.values(targets)) await storeTarget(tools, session, item);
  const lines = [];
  const ask = async (caller, credential, t, [operation, method, path, query, body]) => {
    const isLink = credential === 'link';
    const sent = isLink ? { authorization: 'Bearer ' + t.share } : credential;
    const answer = await session.request({ method, path, query, body, ...sent, as: sent.as ?? null });
    names.learnFrom({ method, path }, answer.body);
    const input = { caller, operation, method, path, ...(query ? { query } : {}), ...(body ? { body } : {}), ...sent, as: sent.as ?? null };
    lines.push(names.hide(JSON.stringify({ input: [input], output: answer })));
  };
  for (const [caller, credential, place] of callers(people, demoKey)) {
    const t = targets[place];
    await resetTarget(session, t);
    for (const operation of operations(t)) await ask(caller, credential, t, operation);
  }
  await resetTarget(session, targets.person);
  for (const operation of wrongCases(targets.person)) await ask('owner', { authorization: 'PinlerSession ' + people.owner.session },
    targets.person, operation);
  tools.file('access.json', '{\n"from": ["apps/api/src/access.ts", "apps/api/src/demo.ts"],\n"targets": ' +
    names.hide(JSON.stringify(Object.values(targets))) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n');
  return { access: lines.length };
}
