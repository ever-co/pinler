// SPDX-License-Identifier: Apache-2.0
// Edges of the rules that a port gets wrong first: written times (good and bad), hosts with ports, user parts and end dots,
// and numbers written as 3.0, 2.5 or 1e3. The old queries decide, over made-up runs.
import { idFor } from './figures.mjs';
import { showingPages } from './rules.mjs';

const moment = '2026-06-15T12:00:00.000Z';
const ago = (days) => new Date(Date.parse(moment) - days * 86400000).toISOString();
const tenant = 'g24';
const context = { prompt: 'Who sells tea?', engine: 'Measured engine', method: 'search-surface', model: 'model-a', market: 'US', language: 'en' };

const days = ['2026-06-10', '2024-02-29', '2026-02-29', '2026-04-31', '2026-13-01', '2026-00-10', '2026-06-00', '0000-01-01', '0001-01-01',
  '9999-12-31', '1970-01-01', '1899-12-31', '2026-6-10', '20260610'];
const times = ['T08:00:00', 'T08:00', 'T08', 'T08:00:00.5', 'T08:00:00.123', 'T08:00:00.123456', 'T08:00:00.1234567', 'T08:00:00.9999995',
  'T24:00:00', 'T24:00:01', 'T23:59:60', 'T23:59:61', 'T25:00:00', 'T08:60:00', 'T8:00:00', 'T08:0:00', 'T08:00:00,5', 't08:00:00',
  ' 08:00:00', 'T', 'T08:00:00.'];
const zones = ['Z', '+00:00', '-00:00', '+01:00', '-05:30', '-12:00', '+14:00', '+15:00', '+23:59', '+24:00', ' +00:00', '+0000', '+01',
  'z', '', ' Z', 'ZZ', '+01:00Z', ' UTC', ' America/New_York'];

const vendorForms = ['2026-06-10 08:00:00 +00:00', '2026-06-10 08:00:00.5 +00:00', '2026-06-10 08:00:00.123456 +02:00',
  '2026-06-10 08:00:00.1234567 -03:00', '2026-06-10 08:00 +00:00', '2026-06-10 08:00:00 +0000', '2026-06-10 08:00:00 Z',
  '2026-06-10 08:00:00  +00:00', '2026-06-10 24:00:00 +00:00', '2026-06-10 23:59:60 +00:00', '2026-02-29 00:00:00 +00:00',
  '2024-02-29 00:00:00 +00:00', '2026-06-10 08:00:00 +14:00', '2026-06-10 08:00:00 +15:00', '2026-06-10 08:00:00 -12:00',
  '2026-06-10 8:00:00 +00:00', '2026-06-10 08:00:00. +00:00', '2026-06-10T08:00:00 +00:00', ' 2026-06-10 08:00:00 +00:00',
  '2026-06-10 08:00:00 +00:00 ', '0000-01-01 00:00:00 +00:00', '9999-12-31 23:59:59 +00:00', '2026-06-10 08:00:00 +01:30'];

const specials = ['2026-06-10Tgarbage Z', '2026-06-10T08:00:00 BC Z', '2026-06-10T08:00:00Z BC', '2026-06-10T08:00:00 PST Z',
  '2026-06-10T08:00:00 GMT+01:00', '2026-06-10TT08:00:00Z', '2026-06-10T08:00:00Z\n', ' 2026-06-10T08:00:00Z', '2026-06-10T08:00:00Z ',
  '２０２６-06-10T08:00:00Z', '2026-06-10T08:00:00＋01:00', '10000-01-01T00:00:00Z', '-2026-06-10T08:00:00Z', 'infinity', 'Infinity',
  '-infinity', 'now', 'today', 'epoch', '', ' ', 'Z', '2026-06-10', '2026-06-10T08:00:00.000Z', '2099-01-01T00:00:00Z',
  '2026-06-15T12:00:00Z', '2026-06-15T12:00:00.000001Z', '2026-06-10T08:00:00.000+01:00', '2026-06-10T08:00:00-01:30'];

function writtenTimes() {
  const strings = new Set();
  for (const day of days) for (const zone of zones) strings.add(day + 'T08:00:00' + zone);
  for (const time of times) for (const zone of zones) strings.add('2026-06-10' + time + zone);
  for (const value of [...vendorForms, ...specials]) strings.add(value);
  return [...strings];
}

// Every written time as the capture time of an answer, once from an ordinary supplier and once from dataforseo, whose
// own form with a space also counts; then values that are no text at all. One run per value, labelled with it.
function captureTimes() {
  const scope = 'rule:capture-times';
  const project = { id: idFor(scope, 'project'), tenant, name: 'Capture times', domain: 'example.com', market: 'US', language: 'en' };
  const strings = writtenTimes();
  const others = [1749542400, 1749542400000, true, null, { at: '2026-06-10T08:00:00Z' }, ['2026-06-10T08:00:00Z']];
  const runs = [];
  for (const providerId of ['serpapi', 'dataforseo']) {
    [...strings, ...others].forEach((observedAt, index) => {
      runs.push({ id: idFor(scope, 'run:' + providerId + ':' + index), label: JSON.stringify(observedAt), projectId: project.id, providerId,
        capability: 'answers', series: 'a'.repeat(64), status: 'completed', input: { prompt: 'Who sells tea?' }, createdAt: ago(1),
        observations: [{ kind: 'answer', label: 'Who sells tea?', value: 'Answer ' + index, details: { ...context, observedAt } }] });
    });
  }
  return { file: 'rule-capture-times', from: ['apps/api/src/answer-measurements.ts', 'apps/api/src/organic-ranks.ts'],
    name: 'when it was captured: ' + strings.length + ' written times and ' + others.length + ' other values, from two suppliers',
    note: 'organic-ranks.ts uses the same two patterns and the same check; rule-ranks.json holds its own cases.',
    steps: [{ projects: [project] }, { runs }, { read: 'answers', projectId: project.id }] };
}

const urls = ['https://rival.example/a', 'https://RIVAL.example/A', 'https://rival.example:8443/a', 'https://user@rival.example/a',
  'https://user:pass@rival.example:8443/a', 'https://rival.example./a', 'https://rival.example../a', 'https://www.rival.example/a',
  'https://WWW.rival.example/a', 'https://shop.rival.example/a', 'https://rival.example', 'https://rival.example?q=1', 'https://rival.example#top',
  'https://rival.example/a#b#c', 'http://rival.example/a', 'HTTP://rival.example/a', 'ftp://rival.example/a', 'https://rival_example.com/a',
  'https://xn--rval-6qa.example/a', 'https://rïval.example/a', 'https://[::1]/a', 'https://127.0.0.1:8080/a', 'https://rival.example:/a',
  'https://rival.example:abc/a', 'https:///a', 'https://-rival.example/a', 'https://rival.example\\a', ' https://rival.example/a',
  'https://rival.example /a', 'https:rival.example/a', '//rival.example/a', 'rival.example/a', 'https://rival.example:443:1/a',
  'https://example.com/own', 'https://www.example.com:443/own', 'https://example.com./own', 'https://EXAMPLE.com/own', 'https://shop.example.com/own',
  'https://notexample.com/own', 'https://example.com.rival.example/own'];

// The three ways an old query takes the host of a link: sources keep the port and the user part, the bucket of a question
// takes letters, digits, dots and hyphens and drops a port and end dots, cited pages stop at a colon.
function hosts() {
  const scope = 'rule:hosts';
  const project = { id: idFor(scope, 'project'), tenant, name: 'Hosts', domain: 'example.com', market: 'US', language: 'en' };
  const runs = urls.map((url, index) => {
    const details = { ...context, supplierSearchId: 'host ' + index };
    return { id: idFor(scope, 'run:' + index), label: url, projectId: project.id, providerId: 'serpapi', capability: 'answers', series: 'a'.repeat(64),
      status: 'completed', input: { prompt: 'Who sells tea?', link: index }, createdAt: ago(1 + (index % 5)), observations: [
        { kind: 'answer', label: 'Who sells tea?', value: 'An answer.', details },
        { kind: 'cited-pages', label: 'Owned pages', value: 0, details: { ...details, coverage: 'supplied' } },
        { kind: 'citation', label: 'Page', value: 'Reference', url, details: { ...details, relationship: 'competing', owned: false, matchedDomain: 'rival.example' } },
      ] };
  });
  return { file: 'rule-hosts', from: ['apps/api/src/answer-measurements.ts', 'apps/api/src/citation-dataset.ts', 'apps/api/src/buyer-questions.service.ts',
    'apps/api/src/cited-sites.ts', 'apps/api/src/dashboard.service.ts'], name: 'hosts with ports, user parts and end dots',
  check: showingPages(['the page of each link']),
  steps: [{ projects: [project] }, { runs }, { read: 'answers', projectId: project.id }, { read: 'questions', projectId: project.id },
    { read: 'cited-pages', name: 'the page of each link', tenant, projectId: project.id, days: '30', limit: '200' }, { read: 'cited-sites', projectId: project.id },
    { read: 'dashboard', tenant, projectId: project.id, days: '30' }] };
}

const writtenNumbers = ['0', '1', '2', '3', '-1', '0.0', '-0', '1.0', '1.00', '1e0', '10e-1', '3.0', '2.5', '1e3', '0.5', '1e-3', '"1"', '"0"', 'true',
  'false', 'null', '[1]', '{"n":1}', '2147483648', '9007199254740993', '1E2', '-0.0'];

// Numbers as a supplier wrote them, kept as written in the stored findings: mention, cited-pages and site readings.
function numbers() {
  const scope = 'rule:numbers';
  const project = { id: idFor(scope, 'project'), tenant, name: 'Numbers', domain: 'example.com', market: 'US', language: 'en' };
  const detailsText = (index) => JSON.stringify({ ...context, supplierSearchId: 'number ' + index });
  const runs = [];
  writtenNumbers.forEach((written, index) => {
    const details = detailsText(index);
    const answerText = '{"kind":"answer","label":"Who sells tea?","value":"An answer.","details":' + details + '}';
    for (const [kind, extra] of [['mention', ''], ['cited-pages', ',"coverage":"supplied"']]) {
      const metric = '{"kind":"' + kind + '","label":"Count","value":' + written + ',"details":' + details.slice(0, -1) + extra + '}}';
      runs.push({ id: idFor(scope, 'run:' + kind + ':' + index), label: kind + ' written ' + written, projectId: project.id, providerId: 'serpapi',
        capability: 'answers', series: 'a'.repeat(64), status: 'completed', input: { prompt: 'Who sells tea?', number: index, kind },
        createdAt: ago(1), observationsText: '[' + answerText + ',' + metric + ']' });
    }
    runs.push({ id: idFor(scope, 'run:reading:' + index), label: 'reading written ' + written, projectId: project.id, providerId: 'dataforseo',
      capability: 'backlinks', series: 'b'.repeat(64), status: 'completed', input: { target: 'site-' + index + '.example' }, createdAt: ago(2),
      observationsText: '[{"kind":"link-metric","label":"referring domains","value":' + written + ',"details":{"metric":"referring_domains"}}]' });
  });
  const sites = writtenNumbers.map((_, index) => 'site-' + index + '.example');
  return { file: 'rule-numbers', from: ['apps/api/src/answer-measurements.ts', 'apps/api/src/citation-dataset.ts', 'apps/api/src/destination-metrics.ts'],
    name: 'numbers written as 3.0, 2.5 or 1e3', note: 'Positions of ranks written this way are in rule-ranks.json.',
    steps: [{ projects: [project] }, { runs }, { read: 'answers', projectId: project.id }, { read: 'questions', projectId: project.id },
      { read: 'site-readings', projectId: project.id, sites }] };
}

export const edgeScenarios = [captureTimes, hosts, numbers];
