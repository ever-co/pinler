// SPDX-License-Identifier: Apache-2.0
// T1004: agency reports over HTTP (`apps/api/src/agency-reports.controller.ts`, `agency-reports.service.ts`), as one
// scenario in order: the old test (`apps/api/test/agency-reports.test.mjs`) by its lines, then the rows of US5 and US6
// at their edges. Ids of reports and approvals and the codes are random in the old code, so the files name them by
// placeholder (`<report:1>`, `<approval:1>`, `<invite:1>`, `<share:1>`; `:upper` is the same value in capitals). Every
// request runs at its own moment (`at`), one second after the one before, unless a case says it runs at once.
import { createHash } from 'node:crypto';
import { firstMoment, idFor, operatorKeys } from '../audits/old-app.mjs';
import { captureRuns } from './project-world.mjs';

function keyOf(name) {
  const key = (name + '-made-up-operator-key-of-the-golden-files-of-spec-027-').padEnd(64, '0');
  if (key.length !== 64) throw new Error('The key of ' + name + ' is not 64 signs long.');
  return key;
}

export const agencyKeys = { agency: keyOf('agency'), clients: keyOf('clients'), crowd: keyOf('crowd') };
const keys = { ...operatorKeys, ...agencyKeys };

function project(name, tenant, domain) {
  return { name, id: idFor('agency', 'project ' + name), tenant, title: 'Private ' + name, domain, market: 'US', language: 'en' };
}

const clientNames = Array.from({ length: 21 }, (_, index) => 'client ' + String(index + 1).padStart(2, '0'));
// Projects without answers that only approve at one moment, so which one loses changes no other answer.
const crowdNames = Array.from({ length: 21 }, (_, index) => 'crowd ' + String(index + 1).padStart(2, '0'));
const projects = [
  project('agency', 'agency', 'agency.example'), project('agency two', 'agency', 'agency-two.example'),
  project('agency three', 'agency', 'agency-three.example'), project('north', 'north', 'site.example'),
  project('south', 'south', 'site.example'),
  ...clientNames.map((name, index) => project(name, 'clients', 'client-' + String(index + 1).padStart(2, '0') + '.example')),
  ...crowdNames.map((name, index) => project(name, 'crowd', 'crowd-' + String(index + 1).padStart(2, '0') + '.example')),
];

// The capture of the old test (lines 52-62), stored twice for north and once for south (lines 74-75); one per client.
const payload = { prompt: 'Private buying question', answer: 'Private answer wording.', engine: 'Private engine',
  comparisonDomains: 'rival.example', citations: ['https://rival.example/private-guide'] };

export async function agencyWorld(tools) {
  const captures = [['north', payload], ['south', payload], ['north', payload],
    ...clientNames.map((name, index) => [name, index % 3 === 0 ? { ...payload, citations: [] } : payload])];
  const timed = captures.map(([owner, input], index) => ({ name: owner + ' capture ' + (index + 1), project: owner, input,
    createdAt: '2026-06-14T10:00:' + String(index).padStart(2, '0') + '.000000Z' }));
  const runs = (await captureRuns(tools, timed, projects)).map((run) => ({ ...run, id: idFor('agency', 'run ' + run.name) }));
  return { from: ['apps/api/test/agency-reports.test.mjs'], projects, runs };
}

// Values the old code makes at random, named by kind in the order they first appear.
class Names {
  constructor() {
    this.values = new Map();
    this.counts = {};
  }

  learn(kind, value) {
    if (typeof value !== 'string' || this.values.has(value)) return;
    this.counts[kind] = (this.counts[kind] ?? 0) + 1;
    this.values.set(value, '<' + kind + ':' + this.counts[kind] + '>');
  }

  // A value named by the caller, such as a session or the workspace of a person.
  learnAs(value, name) {
    if (typeof value === 'string' && !this.values.has(value)) this.values.set(value, name);
  }

  learnFrom(request, body) {
    if (!body || typeof body !== 'object') return;
    const isNewReport = request.method === 'POST' && request.path.endsWith('/agency-reports');
    if (isNewReport) this.learn('report', body.id);
    if (typeof body.token === 'string' && body.token.startsWith('pinv_')) this.learn('invite', body.token);
    if (typeof body.token === 'string' && body.token.startsWith('pshr_')) this.learn('share', body.token);
    if (body.approvalId) this.learn('approval', body.approvalId);
  }

  hide(text) {
    let hidden = text;
    for (const [value, name] of this.values) {
      const isId = /^[0-9a-f-]{36}$/.test(value);
      if (isId) hidden = hidden.replaceAll(value.toUpperCase(), name.slice(0, -1) + ':upper>');
      hidden = hidden.replaceAll(value, name);
    }
    return hidden;
  }
}

const isSummary = (path) => path.includes('/summary') || path.startsWith('/v1/shared/');

class Scenario {
  constructor(session, world) {
    this.session = session;
    this.names = new Names();
    this.lines = [];
    this.elapsed = 0;
    this.ids = Object.fromEntries(world.projects.map((item) => [item.name, item.id]));
    this.privateWords = ['Private', 'private-guide', 'rival.example', 'site.example', '.example/', ...Object.values(this.ids),
      ...world.runs.map((run) => run.id), ...Object.values(keys)];
  }

  // Moves the clock `ms` further, so the next request runs later than one second after the last.
  later(ms) {
    this.elapsed += ms;
  }

  // Moves the clock so that the next request runs one second after `ms` past the first moment.
  until(ms) {
    if (ms < this.elapsed) throw new Error('The clock of the scenario cannot go back.');
    this.elapsed = ms;
  }

  keyOf(name) {
    return keys[name];
  }

  moment() {
    return new Date(Date.parse(firstMoment) + this.elapsed).toISOString();
  }

  // The words no summary may hold: these, and every code the old code made so far.
  assertPrivate(name, request, answer) {
    if (!isSummary(request.path)) return;
    const text = JSON.stringify(answer.body);
    const codes = [...this.names.values.keys()].filter((value) => /^p(inv|shr)_/.test(value));
    const found = [...this.privateWords, ...codes].find((word) => text.includes(word));
    if (found) throw new Error('The summary of "' + name + '" holds a private word.');
  }

  record(item, at, answer) {
    const { name, from, empty: _, ...request } = item;
    this.names.learnFrom(request, answer.body);
    this.issuedAt = this.elapsed;
    this.assertPrivate(name, request, answer);
    const input = { name, ...(from ? { from } : {}), at, ...request };
    this.lines.push(this.names.hide(JSON.stringify({ input: [input], output: answer })));
  }

  async send(item) {
    this.elapsed += 1000;
    const at = this.moment();
    await this.session.setMoment(at);
    const answer = await this.session.request({ method: 'GET', ...item });
    this.record({ method: 'GET', ...item }, at, answer);
    return answer;
  }

  // Requests sent at once, at one moment; each is written in the order given.
  async sendAll(items) {
    this.elapsed += 1000;
    const at = this.moment();
    await this.session.setMoment(at);
    const answers = await Promise.all(items.map((item) => this.session.request({ method: 'GET', ...item })));
    items.forEach((item, index) => this.record({ method: 'GET', ...item, atOnce: true }, at, answers[index]));
    return answers;
  }

  // Requests sent at once whose winners are chance: one case with the requests and the count of each answer.
  async countAtOnce(name, items) {
    this.elapsed += 1000;
    const at = this.moment();
    await this.session.setMoment(at);
    const answers = await Promise.all(items.map((item) => this.session.request(item)));
    const statuses = {};
    const refusals = new Set();
    for (const answer of answers) {
      statuses[answer.status] = (statuses[answer.status] ?? 0) + 1;
      if (answer.status >= 400) refusals.add(answer.body.message);
    }
    const input = { name, at, atOnce: true, requests: items };
    this.lines.push(this.names.hide(JSON.stringify({ input: [input], output: { statuses, refusals: [...refusals].sort() } })));
  }

  // A change the old test makes in the table; the case says it, and the cases after it run on the changed world.
  async move(projectName, tenant, from) {
    await this.session.raw.query('update projects set tenant = $1 where id = $2', [tenant, this.ids[projectName]]);
    const input = { name: 'move: ' + projectName + ' to the workspace ' + tenant, ...(from ? { from } : {}), at: this.moment(),
      move: { project: projectName, to: tenant } };
    this.lines.push(JSON.stringify({ input: [input], output: null }));
  }

  // What the table keeps of a report or an approval: digests of the codes, the time of a withdrawal.
  async stored(name, from, query, values, shape) {
    const { rows } = await this.session.raw.query(query, values);
    const input = { name, ...(from ? { from } : {}), at: this.moment(), stored: query.split(' from ')[1].split(' ')[0] };
    this.lines.push(this.names.hide(JSON.stringify({ input: [input], output: shape(rows[0]) })));
  }

  path(projectName, rest) {
    return '/v1/projects/' + this.ids[projectName] + rest;
  }
}

const digest = (token) => createHash('sha256').update(token).digest('hex');

export { Names, Scenario, digest, clientNames, crowdNames, keys as allKeys };
