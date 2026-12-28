// SPDX-License-Identifier: Apache-2.0
// T1004: the steps of the agency scenario. `oldTestSteps` follows `apps/api/test/agency-reports.test.mjs` line by line;
// the other steps take the rows of US5 and US6 to their edges.
import { idFor } from '../audits/old-app.mjs';
import { clientNames, crowdNames, digest } from './agency.mjs';

const dataset = 'answer-citation-evidence';
const unknownV4 = '7b0c3f52-1f0e-4c51-9d4e-3b8a7c2e9f10';
const unknownV7 = '01890a5d-ac96-774b-bcce-b302099a8057';
const at = (line) => 'apps/api/test/agency-reports.test.mjs:' + line;

function reportPaths(s, owner, reportId) {
  const reports = s.path(owner, '/agency-reports');
  return { reports, path: reports + '/' + reportId, shared: '/v1/shared/agency-reports/' + reportId };
}

const grantOf = (s, client, reportId, token, overrides = {}) => ({ method: 'POST', path: s.path(client, '/agency-approvals'), as: overrides.as ?? tenantOf(client),
  body: { reportId, token, label: client.toUpperCase(), dataset, ...overrides.body } });
const readShared = (shared, token, query) => ({ path: shared, query, as: null, ...(token ? { authorization: 'Bearer ' + token } : {}) });

function tenantOf(name) {
  if (name.startsWith('client')) return 'clients';
  if (name.startsWith('crowd')) return 'crowd';
  if (name.startsWith('agency')) return 'agency';
  return name;
}

export async function oldTestSteps(s) {
  const created = await s.send({ name: 'old test: create a report', from: at('46'), method: 'POST', path: s.path('agency', '/agency-reports'),
    as: 'agency', body: { title: 'Client visibility' } });
  const { path, shared } = reportPaths(s, 'agency', created.body.id);
  const reportId = created.body.id;
  await s.send({ name: 'old test: the summary for a client', from: at('76'), path: path + '/summary', as: 'north' });
  await s.send({ name: 'old test: the summary before any source', from: at('77'), path: path + '/summary', as: 'agency' });
  await s.send({ name: 'old test: the link with an operator key', from: at('78'), ...readShared(shared, s.keyOf('agency')) });
  await s.send({ name: 'old test: the link without a code', from: at('79'), ...readShared(shared) });
  const invite = (await s.send({ name: 'old test: invite', from: at('80'), method: 'POST', path: path + '/invitation', as: 'agency' })).body.token;
  const preview = (client) => s.path(client, '/agency-invitations/preview');
  await s.send({ name: 'old test: the client looks at the invitation', from: at('81-85'), method: 'POST', path: preview('north'), as: 'north',
    body: { token: invite } });
  await s.send({ name: 'old test: another workspace looks through the project of north', from: at('86'), method: 'POST', path: preview('north'),
    as: 'other', body: { token: invite } });
  const grant = (client, overrides) => grantOf(s, client, reportId, invite, overrides);
  await s.send({ name: 'old test: another dataset', from: at('95'), ...grant('north', { body: { dataset: 'raw-runs' } }) });
  await s.send({ name: 'old test: another report', from: at('96'), ...grant('north', { body: { reportId: unknownV4 } }) });
  const [initial] = await s.sendAll([{ name: 'old test: approve', from: at('97-99'), ...grant('north') },
    { name: 'old test: approve again at once', from: at('100'), ...grant('north') }]);
  const north = initial.body.approvalId;
  const issue = (name, from, approvalIds, hours = 24) => s.send({ name, from, method: 'POST', path: path + '/share', as: 'agency',
    body: { approvalIds, hours } });
  await issue('old test: no source', at('103-104'), []);
  await issue('old test: an unknown source', at('103-104'), [unknownV4]);
  await issue('old test: one source twice', at('103-104'), [north, north]);
  await issue('old test: 721 hours', at('105'), [north], 721);
  const first = (await issue('old test: share one source', at('106'), [north])).body.token;
  await s.stored('old test: only digests are kept', at('107-111'), 'select invite_hash, share_hash from agency_reports where id = $1',
    [reportId], (row) => ({ inviteHash: row.invite_hash === digest(invite) ? 'sha256 of <invite:1>' : row.invite_hash,
      shareHash: row.share_hash === digest(first) ? 'sha256 of <share:1>' : row.share_hash }));
  const south = (await s.send({ name: 'old test: south approves', from: at('112'), ...grant('south') })).body.approvalId;
  await s.send({ name: 'old test: the first link', from: at('113'), ...readShared(shared, first) });
  const next = (await issue('old test: share both', at('114'), [north, south])).body.token;
  await s.send({ name: 'old test: the first link after a new one', from: at('115'), ...readShared(shared, first) });
  await s.send({ name: 'old test: no source per page', from: at('116'), ...readShared(shared, next, 'limit=0') });
  await s.send({ name: 'old test: the first page of one source', from: at('117-152'), ...readShared(shared, next, 'limit=1') });
  await s.send({ name: 'old test: the second page of one source', from: at('117-152'), ...readShared(shared, next, 'limit=1&offset=1') });
  const withdraw = (client, as, approvalId) => ({ method: 'DELETE', path: s.path(client, '/agency-approvals/' + approvalId), as });
  await s.send({ name: 'old test: south withdraws the approval of north', from: at('153'), ...withdraw('north', 'south', north) });
  await s.send({ name: 'old test: north withdraws', from: at('154'), ...withdraw('north', 'north', north) });
  await s.send({ name: 'old test: the link after the withdrawal', from: at('155'), ...readShared(shared, next) });
  const renewed = (await s.send({ name: 'old test: north approves again', from: at('156-157'), ...grant('north') })).body.approvalId;
  await s.send({ name: 'old test: the link keeps its sources', from: at('158'), ...readShared(shared, next) });
  await s.send({ name: 'old test: the summary for the agency', from: at('159'), path: path + '/summary', as: 'agency' });
  await s.move('south', 'other', at('160'));
  await s.send({ name: 'old test: the link after south moved', from: at('161'), ...readShared(shared, next) });
  await s.send({ name: 'old test: end the link', from: at('162'), method: 'DELETE', path: path + '/share', as: 'agency' });
  await s.send({ name: 'old test: the ended link', from: at('163'), ...readShared(shared, next) });
  const expired = (await issue('old test: share for 24 hours', at('164'), [renewed])).body.token;
  s.later(24 * 3_600_000);
  await s.send({ name: 'old test: the link after its end', from: at('165-169'), ...readShared(shared, expired) });
  const final = (await issue('old test: share again', at('170'), [renewed])).body.token;
  await s.send({ name: 'old test: stop inviting', from: at('171'), method: 'DELETE', path: path + '/invitation', as: 'agency' });
  await s.send({ name: 'old test: the stopped invitation', from: at('172'), method: 'POST', path: preview('north'), as: 'north',
    body: { token: invite } });
  await s.send({ name: 'old test: the link after the invitation stopped', from: at('173'), ...readShared(shared, final) });
  await s.move('agency', 'other', at('174'));
  await s.send({ name: 'old test: the link after the agency project moved', from: at('175'), ...readShared(shared, final) });
  await s.send({ name: 'old test: the summary after the agency project moved', from: at('176'), path: path + '/summary', as: 'agency' });
  await s.send({ name: 'old test: the summary for the new workspace', from: at('177'), path: path + '/summary', as: 'other' });
  await s.send({ name: 'approvals of north after the agency project moved', path: s.path('north', '/agency-approvals'), as: 'north' });
}

// Titles of a report, each limit from both sides, also in letters of two and four bytes, and bodies as sent.
export async function createSteps(s) {
  const reports = s.path('agency two', '/agency-reports');
  const post = (name, body, bodyText) => s.send({ name: 'create: ' + name, method: 'POST', path: reports, as: 'agency',
    ...(bodyText === undefined ? { body } : { bodyText }) });
  const titles = [['an empty title', ''], ['a title of spaces', '   '], ['a title of 100 signs', 'x'.repeat(100)],
    ['a title of 101 signs', 'x'.repeat(101)], ['100 signs with spaces outside', '  ' + 'y'.repeat(100) + '  '],
    ['100 accented letters', 'é'.repeat(100)], ['101 accented letters', 'é'.repeat(101)],
    ['100 signs outside the basic plane', '\u{1F600}'.repeat(100)], ['101 signs outside the basic plane', '\u{1F600}'.repeat(101)],
    ['100 letters and a variation selector', 'v'.repeat(100) + '\uFE0F'], ['101 letters and a variation selector', 'v'.repeat(101) + '\uFE0F'],
    ['a tab inside', 'Tab\tinside'], ['a line end at the end', 'Line end\n']];
  for (const [name, title] of titles) await post(name, { title });
  await post('a title that is a number', undefined, '{"title": 5}');
  await post('a title that is null', undefined, '{"title": null}');
  await post('no title', undefined, '{}');
  await post('an unknown member', undefined, '{"title": "Known", "owner": "x"}');
  await post('two refusals: an unknown member and no title', undefined, '{"owner": "x"}');
  await post('broken JSON', undefined, '{"title": ');
  await post('a list', undefined, '[]');
  await post('no body', undefined, '');
  await s.send({ name: 'create: on a project of another workspace', method: 'POST', path: reports, as: 'north', body: { title: 'Elsewhere' } });
  await s.send({ name: 'create: two refusals, no title on a project of another workspace', method: 'POST', path: reports, as: 'north',
    body: { title: '' } });
  await s.send({ name: 'create: a project id that is no id', method: 'POST', path: '/v1/projects/not-an-id/agency-reports', as: 'agency',
    body: { title: 'No id' } });
  const list = (name, query, as = 'agency', owner = 'agency two') => s.send({ name: 'list: ' + name, path: s.path(owner, '/agency-reports'),
    query, as });
  await list('newest first', undefined);
  await list('the first two', 'limit=2');
  await list('after the first two', 'limit=2&offset=2');
  await list('after the last', 'offset=50');
  await list('no report per page', 'limit=0');
  await list('a project without reports', undefined, 'agency', 'agency three');
  await list('a project of another workspace', undefined, 'north');
}

// Invitations: a new code replaces the old one, a code ends after seven days, the forms of a code.
export async function inviteSteps(s) {
  const created = await s.send({ name: 'invite: a report to invite to', method: 'POST', path: s.path('agency two', '/agency-reports'),
    as: 'agency', body: { title: 'Edge report' } });
  const reportId = created.body.id;
  const { path } = reportPaths(s, 'agency two', reportId);
  const invite = (name, target = path, as = 'agency') => s.send({ name: 'invite: ' + name, method: 'POST', path: target + '/invitation', as });
  const first = (await invite('the first code')).body.token;
  const second = (await invite('a second code')).body.token;
  const preview = (name, token, as = 'north', client = 'north', bodyText) => s.send({ name: 'preview: ' + name, method: 'POST',
    path: s.path(client, '/agency-invitations/preview'), as, ...(bodyText === undefined ? { body: { token } } : { bodyText }) });
  await preview('the replaced code', first);
  await preview('the new code', second);
  await invite('through another project of the agency', reportPaths(s, 'agency three', reportId).path);
  const capital = (await invite('a report id in capitals', reportPaths(s, 'agency two', reportId.toUpperCase()).path)).body.token;
  const capitalAt = s.issuedAt;
  await invite('an unknown report id of version 7', reportPaths(s, 'agency two', unknownV7).path);
  await invite('a report id that is no id', reportPaths(s, 'agency two', 'not-an-id').path);
  await invite('from a project of another workspace', path, 'north');
  await preview('a code too short', 'pinv_short');
  await preview('a code of 42 signs', 'pinv_' + 'a'.repeat(42));
  await preview('a code of 44 signs', 'pinv_' + 'a'.repeat(44));
  await preview('an unknown code of the right form', 'pinv_' + 'a'.repeat(43));
  await preview('a link code', 'pshr_' + 'a'.repeat(43));
  await preview('no code', undefined, 'north', 'north', '{}');
  await preview('an unknown member', undefined, 'north', 'north', JSON.stringify({ token: second, extra: true }));
  await preview('a project of another workspace', second, 'south', 'north');
  await preview('two refusals: a short code on a project of another workspace', 'pinv_short', 'south', 'north');
  await preview('the code made through the id in capitals', capital);
  s.until(capitalAt + 7 * 24 * 3_600_000 - 2000);
  await preview('one second before the end of the code', capital);
  await preview('at the end of the code', capital);
  const third = (await invite('a code after the end')).body.token;
  return { reportId, path, invite: third };
}

// Approvals: labels at their limits, the same label again, another label, the forms of the report id.
export async function approveSteps(s, { reportId, invite }) {
  const send = (name, client, overrides) => s.send({ name: 'approve: ' + name, ...grantOf(s, client, reportId, invite, overrides) });
  const label = (text) => ({ body: { label: text } });
  await send('an empty label', 'north', label(''));
  await send('a label of spaces', 'north', label('   '));
  await send('a label of 81 signs', 'north', label('n'.repeat(81)));
  await send('a label of 80 signs', 'north', label('n'.repeat(80)));
  await send('the same label again', 'north', label('n'.repeat(80)));
  await send('the same label with spaces outside', 'north', label(' ' + 'n'.repeat(80) + ' '));
  await send('another label', 'north', label('Another label'));
  await send('81 accented letters', 'client 01', label('\u00e9'.repeat(81)));
  await send('80 accented letters', 'client 01', label('\u00e9'.repeat(80)));
  await send('81 signs outside the basic plane', 'client 02', label('\u{1F600}'.repeat(81)));
  await send('80 signs outside the basic plane', 'client 02', label('\u{1F600}'.repeat(80)));
  await send('81 letters and a variation selector', 'client 03', label('v'.repeat(81) + '\uFE0F'));
  await send('80 letters and a variation selector', 'client 03', label('v'.repeat(80) + '\uFE0F'));
  await send('a label with spaces outside', 'client 04', label('  Padded  '));
  await send('the trimmed label again', 'client 04', label('Padded'));
  await send('another dataset', 'client 05', { body: { dataset: 'raw-runs' } });
  await send('a report id in capitals', 'client 05', { body: { reportId: reportId.toUpperCase() } });
  await send('a report id of version 7', 'client 05', { body: { reportId: unknownV7 } });
  await send('a report id that is no id', 'client 05', { body: { reportId: 'not-an-id' } });
  await send('a code of the right form nobody made', 'client 05', { body: { token: 'pinv_' + 'b'.repeat(43) } });
  await send('the project of another workspace', 'client 05', { as: 'north' });
  await send('two refusals: another dataset on the project of another workspace', 'client 05', { as: 'north', body: { dataset: 'raw-runs' } });
  await s.send({ name: 'approve: an unknown member', method: 'POST', path: s.path('client 04', '/agency-approvals'), as: 'clients',
    body: { reportId, token: invite, label: 'Extra', dataset, extra: 1 } });
  await s.send({ name: 'approve: a label that is a number', method: 'POST', path: s.path('client 04', '/agency-approvals'), as: 'clients',
    bodyText: '{"reportId": "' + reportId + '", "token": "' + invite + '", "label": 5, "dataset": "' + dataset + '"}' });
}

// Twenty sources: the twenty-first is refused, only live approvals count, a project that changed its workspace.
export async function limitSteps(s) {
  const created = await s.send({ name: 'twenty: a report for twenty sources', method: 'POST', path: s.path('agency two', '/agency-reports'),
    as: 'agency', body: { title: 'Twenty sources' } });
  const reportId = created.body.id;
  const { path, shared } = reportPaths(s, 'agency two', reportId);
  const invite = (await s.send({ name: 'twenty: invite', method: 'POST', path: path + '/invitation', as: 'agency' })).body.token;
  const labels = ['Zeta', 'alpha', 'Émile', 'Beta', '北京', 'beta', 'Alpha', '\u{1F600} smile', 'a', 'A', 'zeta', 'Omega',
    'émile', 'باب', 'Tab\there', '"Quoted"', 'Back\\slash', 'Same label', 'Same label', 'Last', 'Twenty-first'];
  const approvals = {};
  for (const [index, client] of clientNames.entries()) {
    const body = { label: labels[index] };
    const answer = await s.send({ name: 'twenty: ' + client + ' approves', ...grantOf(s, client, reportId, invite, { body }) });
    approvals[client] = answer.body.approvalId;
  }
  const withdraw = (name, client, approvalId, as = 'clients') => s.send({ name: 'withdraw: ' + name, method: 'DELETE',
    path: s.path(client, '/agency-approvals/' + approvalId), as });
  await withdraw('client 01', 'client 01', approvals['client 01']);
  await s.stored('withdraw: the time of the withdrawal', undefined, 'select revoked_at from agency_sources where approval_id = $1',
    [approvals['client 01']], (row) => ({ revokedAt: row.revoked_at.toISOString() }));
  await withdraw('client 01 again', 'client 01', approvals['client 01']);
  await s.stored('withdraw: the time after a second withdrawal', undefined, 'select revoked_at from agency_sources where approval_id = $1',
    [approvals['client 01']], (row) => ({ revokedAt: row.revoked_at.toISOString() }));
  const last = await s.send({ name: 'twenty: client 21 after a withdrawal', ...grantOf(s, 'client 21', reportId, invite,
    { body: { label: labels[20] } }) });
  approvals['client 21'] = last.body.approvalId ?? approvals['client 21'];
  await s.send({ name: 'twenty: client 01 again', ...grantOf(s, 'client 01', reportId, invite, { body: { label: labels[0] } }) });
  await withdraw('an id in capitals', 'client 03', approvals['client 03'].toUpperCase());
  await withdraw('an unknown id', 'client 04', unknownV4);
  await withdraw('through another project of the same workspace', 'client 05', approvals['client 04']);
  await withdraw('from the agency', 'client 04', approvals['client 04'], 'agency');
  await withdraw('an id that is no id', 'client 04', 'not-an-id');
  await s.move('client 02', 'other');
  await s.send({ name: 'twenty: the sources after client 02 moved', path: path + '/sources', as: 'agency' });
  const replaced = await s.send({ name: 'twenty: the new workspace approves client 02', ...grantOf(s, 'client 02', reportId, invite,
    { as: 'other', body: { label: 'New owner' } }) });
  await s.send({ name: 'twenty: approvals of the old workspace', path: s.path('client 02', '/agency-approvals'), as: 'clients' });
  await s.send({ name: 'twenty: approvals of the new workspace', path: s.path('client 02', '/agency-approvals'), as: 'other' });
  const sources = (name, query, as = 'agency', target = path) => s.send({ name: 'sources: ' + name, path: target + '/sources', query, as });
  const listed = await sources('by approval time', undefined);
  await sources('five after five', 'limit=5&offset=5');
  await sources('no source per page', 'limit=0');
  await sources('a report id in capitals', undefined, 'agency', reportPaths(s, 'agency two', reportId.toUpperCase()).path);
  await sources('through another project of the agency', undefined, 'agency', reportPaths(s, 'agency three', reportId).path);
  await sources('from a client', undefined, 'clients');
  await s.send({ name: 'approvals: of client 05', path: s.path('client 05', '/agency-approvals'), as: 'clients' });
  await s.send({ name: 'approvals: no approval per page', path: s.path('client 05', '/agency-approvals'), query: 'limit=0', as: 'clients' });
  const live = listed.body.map((source) => source.approvalId);
  return { reportId, path, shared, invite, live, approvals: { ...approvals, 'client 02': replaced.body.approvalId } };
}

// Twenty-one projects approve at one moment: twenty are taken, one is refused, which one is chance, so only counts.
export async function atOnceSteps(s) {
  const created = await s.send({ name: 'at once: a report', method: 'POST', path: s.path('agency two', '/agency-reports'), as: 'agency',
    body: { title: 'At once' } });
  const reportId = created.body.id;
  const { path } = reportPaths(s, 'agency two', reportId);
  const invite = (await s.send({ name: 'at once: invite', method: 'POST', path: path + '/invitation', as: 'agency' })).body.token;
  await s.countAtOnce('at once: twenty-one projects approve', crowdNames.map((name) => grantOf(s, name, reportId, invite)));
  await s.stored('at once: live approvals', undefined, 'select count(*)::int as live from agency_sources where report_id = $1 and revoked_at is null',
    [reportId], (row) => ({ live: row.live }));
}

// The link: its body at the edges, its forms of a code, frozen sources, its end by time.
export async function shareSteps(s, { reportId, path, shared, invite, live, approvals }) {
  const fillers = Array.from({ length: 21 }, (_, index) => idFor('agency', 'unknown approval ' + index));
  const tooMany = [...live, ...fillers].slice(0, 21);
  const issue = (name, body, bodyText) => s.send({ name: 'share: ' + name, method: 'POST', path: path + '/share', as: 'agency',
    ...(bodyText === undefined ? { body } : { bodyText }) });
  const one = approvals['client 05'];
  if (!live.includes(one)) throw new Error('The approval of client 05 is not live.');
  await issue('twenty-one sources', { approvalIds: tooMany });
  await issue('a withdrawn source', { approvalIds: [approvals['client 01']] });
  await issue('an id that is no id', { approvalIds: ['not-an-id'] });
  await issue('an id of version 7', { approvalIds: [unknownV7] });
  const capital = await issue('an id in capitals', { approvalIds: [one.toUpperCase()] });
  await s.send({ name: 'link: made from an id in capitals', path: shared, as: null, authorization: 'Bearer ' + capital.body.token });
  await issue('a source of another report', { approvalIds: [unknownV4] });
  await issue('ids as text', { approvalIds: one });
  for (const [name, hours] of [['0 hours', '0'], ['721 hours', '721'], ['hours as text', '"24"'], ['1.5 hours', '1.5'], ['-0 hours', '-0'],
    ['24.0 hours', '24.0'], ['1e1 hours', '1e1'], ['1 hour', '1'], ['720 hours', '720']]) {
    await issue(name, undefined, '{"approvalIds": ["' + one + '"], "hours": ' + hours + '}');
  }
  await issue('two refusals: twenty-one sources and 0 hours', undefined, JSON.stringify({ approvalIds: tooMany }).replace('}', ', "hours": 0}'));
  await issue('an unknown member', { approvalIds: [one], hours: 24, extra: 1 });
  await s.send({ name: 'share: from a project of another workspace', method: 'POST', path: path + '/share', as: 'north',
    body: { approvalIds: [one] } });
  const all = await issue('every live source, the hours by default', { approvalIds: live });
  const token = all.body.token;
  const read = (name, authorization, query, target = shared) => s.send({ name: 'link: ' + name, path: target, query, as: null,
    ...(authorization === undefined ? {} : { authorization }) });
  await read('all sources', 'Bearer ' + token);
  await read('the first five', 'Bearer ' + token, 'limit=5');
  await read('after the last', 'Bearer ' + token, 'offset=50');
  await read('a page limit of 201', 'Bearer ' + token, 'limit=201');
  await read('a code of 42 signs', 'Bearer pshr_' + 'd'.repeat(42));
  await read('a code of 44 signs', 'Bearer ' + token + 'a');
  await read('bearer in small letters', 'bearer ' + token);
  await read('two spaces', 'Bearer  ' + token);
  await read('the code alone', token);
  await read('an invitation code', 'Bearer pinv_' + 'd'.repeat(43));
  await read('an unknown code of the right form', 'Bearer pshr_' + 'c'.repeat(43));
  await read('the code on another report', 'Bearer ' + token, undefined, '/v1/shared/agency-reports/' + unknownV4);
  await read('a report id in capitals', 'Bearer ' + token, undefined, '/v1/shared/agency-reports/' + reportId.toUpperCase());
  await read('a report id that is no id', 'Bearer ' + token, undefined, '/v1/shared/agency-reports/not-an-id');
  await s.send({ name: 'summary: the agency', path: path + '/summary', as: 'agency' });
  await s.send({ name: 'summary: after the last', path: path + '/summary', query: 'offset=50', as: 'agency' });
  await s.send({ name: 'summary: from a client', path: path + '/summary', as: 'clients' });
  await s.send({ name: 'summary: through another project of the agency', path: reportPaths(s, 'agency three', reportId).path + '/summary',
    as: 'agency' });
  await s.send({ name: 'frozen: client 05 withdraws', method: 'DELETE', path: s.path('client 05', '/agency-approvals/' + one), as: 'clients' });
  const again = await s.send({ name: 'frozen: client 05 approves again', ...grantOf(s, 'client 05', reportId, invite,
    { body: { label: 'Back again' } }) });
  await read('without the new approval', 'Bearer ' + token);
  const hour = await issue('the new approval for one hour', { approvalIds: [again.body.approvalId ?? one], hours: 1 });
  s.until(s.issuedAt + 3_600_000 - 2000);
  await read('one second before its end', 'Bearer ' + hour.body.token);
  await read('at its end', 'Bearer ' + hour.body.token);
  const kept = await issue('a link to end', { approvalIds: [again.body.approvalId, live.find((id) => id !== one)] });
  await s.send({ name: 'share: end it', method: 'DELETE', path: path + '/share', as: 'agency' });
  await s.send({ name: 'share: end it again', method: 'DELETE', path: path + '/share', as: 'agency' });
  await read('after its end', 'Bearer ' + kept.body.token);
  await s.send({ name: 'invite: stop inviting', method: 'DELETE', path: path + '/invitation', as: 'agency' });
  await s.send({ name: 'invite: stop inviting again', method: 'DELETE', path: path + '/invitation', as: 'agency' });
  await s.send({ name: 'sources: after the invitation stopped', path: path + '/sources', query: 'limit=3', as: 'agency' });
}
