// SPDX-License-Identifier: Apache-2.0
// Made-up audits for the route cases of T1003: dates at the edges of a day, ties in one millisecond and in one
// microsecond, pairs that the comparison refuses, a campaign with every reason to leave a run out, and a campaign of 300
// audits for acceptance 7. Times are written as PostgreSQL reads them, so microseconds stay.
import { idFor } from './old-app.mjs';

const home = 'https://edges.example/';
const page = (value) => [
  { kind: 'audit', label: 'Page title', value: 'Edges', url: home, details: { method: 'http' } },
  { kind: 'audit', label: 'Meta description', value, url: home, details: { method: 'http' } },
  { kind: 'audit-coverage', label: 'Discovered pages inspected', value: 1,
    details: { inspectedUrls: [home], attempts: [], reasons: [], remaining: 0 } },
];
const findings = (value) => (value === null ? [{ title: 'Add a description', reason: 'Recorded page check.', evidence: [1] }] : []);

function audit(name, createdAt, fields = {}) {
  const value = fields.value === undefined ? null : fields.value;
  return { name, createdAt, input: { url: home, maxPages: 3 }, series: 'dates', status: 'completed', observations: page(value),
    recommendations: findings(value), project: 'edges', ...fields, value: undefined };
}

const dateRuns = () => [
  audit('last microsecond of January', '2025-01-31 23:59:59.999999+00'),
  audit('first moment of February', '2025-02-01 00:00:00+00'),
  audit('noon of the first of February', '2025-02-01 12:00:00.0005+00'),
  audit('last microsecond of the first of February', '2025-02-01 23:59:59.999999+00'),
  audit('first moment of the second of February', '2025-02-02 00:00:00+00', { status: 'failed', observations: [], recommendations: [] }),
  audit('a leap day', '2024-02-29 12:00:00+00', { status: 'queued', observations: [], recommendations: [] }),
  audit('the first year', '0001-01-01 00:00:00+00'),
  audit('the last year', '9999-12-31 23:59:59.999999+00'),
  audit('a tie at microsecond 123001', '2025-03-01 10:00:00.123001+00'),
  audit('a tie at microsecond 123999', '2025-03-01 10:00:00.123999+00'),
  audit('a tie at microsecond 123500', '2025-03-01 10:00:00.1235+00'),
  audit('the same microsecond 123500, second', '2025-03-01 10:00:00.1235+00'),
  audit('the same microsecond 123500, third', '2025-03-01 10:00:00.1235+00'),
  audit('a running audit', '2025-03-02 00:00:00+00', { status: 'running', observations: [], recommendations: [] }),
  audit('another provider', '2025-02-01 06:00:00+00', { providerId: 'another-provider' }),
  audit('another capability', '2025-02-01 06:00:00+00', { capability: 'snapshot' }),
  audit('another project', '2025-02-01 06:00:00+00', { project: 'foreign' }),
];

const pairRuns = () => [
  audit('pair first', '2025-04-01 10:00:00.1+00', { series: 'pairs' }),
  audit('pair in the same millisecond', '2025-04-01 10:00:00.1009+00', { series: 'pairs', value: 'Summary' }),
  audit('pair later', '2025-04-02 00:00:00+00', { series: 'pairs', value: 'Summary' }),
  audit('pair running', '2025-04-03 00:00:00+00', { series: 'pairs', status: 'running', observations: [], recommendations: [] }),
  audit('pair of another limit', '2025-04-04 00:00:00+00', { series: 'pairs', input: { url: home, maxPages: 9 } }),
  audit('pair without a series', '2025-04-05 00:00:00+00', { series: '' }),
  audit('pair without a series, later', '2025-04-06 00:00:00+00', { series: '' }),
  audit('pair failed', '2025-04-07 00:00:00+00', { series: 'pairs', status: 'failed', observations: [], recommendations: [] }),
  audit('pair of another project', '2025-04-08 00:00:00+00', { series: 'pairs', project: 'foreign' }),
];

const campaign = (name, createdAt, fields = {}) => audit(name, createdAt, { series: 'campaign', ...fields });

const campaignRuns = () => [
  campaign('campaign before the dates', '2025-05-31 23:59:59.999+00'),
  campaign('campaign first', '2025-06-01 00:00:00+00', { value: 'Summary' }),
  campaign('campaign tie, earlier microsecond', '2025-06-02 08:00:00.5001+00'),
  campaign('campaign tie, later microsecond', '2025-06-02 08:00:00.5009+00', { value: 'Summary' }),
  campaign('campaign running', '2025-06-03 00:00:00+00', { status: 'running', observations: [], recommendations: [] }),
  campaign('campaign fifth', '2025-06-04 00:00:00+00'),
  campaign('campaign limit as text', '2025-06-05 00:00:00+00', { input: { url: home, maxPages: '3' }, value: 'Summary' }),
  campaign('campaign address in capitals', '2025-06-06 00:00:00+00', { input: { url: 'https://EDGES.example:443/#x', maxPages: 3 } }),
  campaign('campaign address of the wrong type', '2025-06-06 12:00:00+00', { input: { url: 5, maxPages: 3 } }),
  campaign('campaign anchor after the dates', '2025-07-01 00:00:00+00', { value: 'Summary' }),
  campaign('campaign page text and a sitemap', '2025-06-01 06:00:00+00',
    { input: { html: '<p>x</p>', sitemapUrl: home + 'map.xml', maxPages: 3 } }),
  campaign('campaign links and a sitemap', '2025-06-01 07:00:00+00',
    { input: { url: home, discovery: 'links', sitemapUrl: home + 'map.xml', maxPages: 3 } }),
  campaign('campaign address that does not parse', '2025-06-01 08:00:00+00', { input: { url: 'not an address', maxPages: 3 } }),
  campaign('campaign sitemap that does not parse', '2025-06-01 09:00:00+00', { input: { url: home, sitemapUrl: 'map.xml', maxPages: 3 } }),
  campaign('campaign unknown discovery', '2025-06-01 10:00:00+00', { input: { url: home, discovery: 'pages', maxPages: 3 } }),
  campaign('campaign series of spaces', '2025-06-01 11:00:00+00', { series: '   ' }),
  campaign('campaign limit of zero', '2025-06-01 12:00:00+00', { input: { url: home, maxPages: 0 } }),
  campaign('campaign input that is a list', '2025-06-01 13:00:00+00', { inputText: '[1, 2]' }),
  campaign('campaign limit that is true', '2025-06-01 14:00:00+00', { input: { url: home, maxPages: true } }),
  campaign('campaign page text that is null', '2025-06-01 15:00:00+00', { input: { url: home, html: null, maxPages: 3 } }),
];

// 300 audits of one campaign: runs of three share a millisecond, some share a microsecond, and every 37th is not completed.
function bigCampaignRuns() {
  const runs = [];
  const statuses = ['running', 'failed', 'queued'];
  for (let index = 0; index < 300; index++) {
    const millisecond = Math.floor(index / 3);
    const position = index % 3;
    const sharesMicrosecond = position === 2 && index % 2 === 0;
    const micro = String(sharesMicrosecond ? 301 : position * 300 + 1).padStart(3, '0');
    const second = String(millisecond % 60).padStart(2, '0');
    const minute = String(Math.floor(millisecond / 60)).padStart(2, '0');
    const createdAt = '2025-08-01 09:' + minute + ':' + second + '.' + String(millisecond % 1000).padStart(3, '0') + micro + '+00';
    const notDone = index % 37 === 36;
    const value = index % 4 === 0 ? 'Summary' : null;
    const fields = { series: 'big', project: 'big', value };
    if (notDone) Object.assign(fields, { status: statuses[index % 3], observations: [], recommendations: [] });
    runs.push(audit('big ' + String(index + 1).padStart(3, '0'), createdAt, fields));
  }
  return runs;
}

export function edgeWorld() {
  const scope = 'route-edges';
  const projects = [
    { name: 'edges', id: idFor(scope, 'edges'), tenant: 'alpha', title: 'Edges', domain: 'edges.example' },
    { name: 'foreign', id: idFor(scope, 'foreign'), tenant: 'beta', title: 'Edges', domain: 'edges.example' },
    { name: 'big', id: idFor(scope, 'big'), tenant: 'alpha', title: 'Big campaign', domain: 'edges.example' },
  ];
  const runs = [...dateRuns(), ...pairRuns(), ...campaignRuns(), ...bigCampaignRuns()]
    .map(({ value: _value, ...run }) => run);
  return { scope, from: 'tests/record/audits/edge-world.mjs', projects, runs };
}
