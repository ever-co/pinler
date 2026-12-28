// SPDX-License-Identifier: Apache-2.0
// Made-up questions at the edges of the destinations engine: the form of a playbook, loading the catalogue from files,
// staleness, templates, slugs, paths and the requirements a product meets or not.
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export const basePlaybook = {
  schemaVersion: 1, id: 'github:example-org/awesome-example', revision: 2, kind: 'curated-list', name: 'Awesome Example',
  url: 'https://github.com/example-org/awesome-example', topics: ['databases'], accepts: ['mcp-server', 'library'],
  method: 'github-pull-request', automation: 'automatic',
  target: { layout: 'markdown-list', repository: 'example-org/awesome-example', file: 'README.md', sections: 'by-heading', ordering: 'alphabetical' },
  entry: { template: '[{{name}}]({{url}}) - {{summary}}', summaryMaxLength: 80 }, pullRequest: { title: 'Add {{name}}' },
  policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07',
};
const form = { ...basePlaybook, id: 'directory:example', kind: 'directory', url: 'https://directory.example.com', method: 'web-form',
  automation: 'prepared', target: undefined, entry: undefined, pullRequest: undefined, form: { url: 'https://directory.example.com/submit' } };
const issue = { ...basePlaybook, method: 'github-issue', automation: 'prepared', target: undefined, entry: undefined, pullRequest: undefined,
  issue: { repository: 'example-org/awesome-example', title: 'Add {{name}}', body: '{{name}}: {{summary}}' } };
const registry = { schemaVersion: 1, id: 'registry:example', revision: 1, kind: 'registry', name: 'Example Registry',
  url: 'https://registry.example.com', topics: ['mcp'], accepts: ['mcp-server'], method: 'registry-api', automation: 'automatic',
  registry: { api: 'mcp-registry' }, policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07' };
const perFile = { ...basePlaybook, automation: 'prepared', entry: undefined,
  target: { layout: 'file-per-entry', repository: 'example-org/awesome-example', path: 'data/{{slug}}.yml', content: 'name: {{name|json}}\n' } };
const over = (base, changes) => ({ ...base, ...changes });
const text = (length, letter = 'a') => letter.repeat(length);

// Each made-up playbook with what it tries. The old schema answers whether it takes it, and the sentence of each refusal.
export const playbooks = [
  ['a list that takes entries automatically', basePlaybook],
  ['a form', form], ['an issue', issue], ['the registry', registry], ['one file per entry', perFile],
  ['defaults are filled in', over(form, { cost: undefined, staleAfterDays: undefined, eligibility: undefined })],
  ['words are trimmed before they are counted', over(form, { name: '  ' + text(160, 'n') + '  ', description: ' ' + text(480, 'd') + ' ' })],
  ['a name one too long after trimming', over(form, { name: ' ' + text(161, 'n') + ' ' })],
  ['a name of blanks', over(form, { name: '   ' })],
  ['an unknown member at the top', over(form, { homepage: 'https://directory.example.com' })],
  ['an unknown member in the policy', over(form, { policy: { generatedText: 'allowed', tone: 'calm' } })],
  ['an unknown member in a target', over(basePlaybook, { target: { ...basePlaybook.target, branch: 'main' } })],
  ['a template field nobody documented', over(basePlaybook, { entry: { template: '[{{name}}]({{homepage}})', summaryMaxLength: 80 } })],
  ['a template with a stray brace', over(basePlaybook, { entry: { template: '[{{name}}] }} {{summary}}', summaryMaxLength: 80 } })],
  ['a bullet in the entry template', over(basePlaybook, { entry: { template: '- [{{name}}]({{url}})', summaryMaxLength: 80 } })],
  ['a star bullet in the entry template', over(basePlaybook, { entry: { template: '* [{{name}}]({{url}})', summaryMaxLength: 80 } })],
  ['summary limits at their edges 19', over(basePlaybook, { entry: { ...basePlaybook.entry, summaryMaxLength: 19 } })],
  ['summary limits at their edges 20', over(basePlaybook, { entry: { ...basePlaybook.entry, summaryMaxLength: 20 } })],
  ['summary limits at their edges 500', over(basePlaybook, { entry: { ...basePlaybook.entry, summaryMaxLength: 500 } })],
  ['summary limits at their edges 501', over(basePlaybook, { entry: { ...basePlaybook.entry, summaryMaxLength: 501 } })],
  ['stale after 6 days', over(form, { staleAfterDays: 6 })], ['stale after 7 days', over(form, { staleAfterDays: 7 })],
  ['stale after 365 days', over(form, { staleAfterDays: 365 })], ['stale after 366 days', over(form, { staleAfterDays: 366 })],
  ['a date that does not exist is taken', over(form, { verifiedAt: '2026-13-45' })],
  ['a date with a time is refused', over(form, { verifiedAt: '2026-12-07T00:00:00Z' })],
  ['no topic', over(form, { topics: [] })], ['twelve topics', over(form, { topics: Array.from({ length: 12 }, (_, i) => 'topic ' + i) })],
  ['thirteen topics', over(form, { topics: Array.from({ length: 13 }, (_, i) => 'topic ' + i) })],
  ['accepts nothing', over(form, { accepts: [] })], ['an unknown kind of product', over(form, { accepts: ['robot'] })],
  ['an id at its longest', over(form, { id: 'directory:' + text(159) })], ['an id one too long', over(form, { id: 'directory:' + text(160) })],
  ['an id with capitals', over(form, { id: 'directory:Example' })], ['an id of another kind', over(form, { id: 'website:example' })],
  ['revision zero', over(form, { revision: 0 })], ['revision as a fraction', over(form, { revision: 1.5 })],
  ['an http address', over(form, { url: 'http://directory.example.com' })],
  ['an owner of 39 letters', over(basePlaybook, { id: 'github:' + text(39, 'o') + '/list', target: { ...basePlaybook.target, repository: text(39, 'o') + '/list' } })],
  ['an owner of 40 letters', over(basePlaybook, { id: 'github:' + text(40, 'o') + '/list', target: { ...basePlaybook.target, repository: text(40, 'o') + '/list' } })],
  ['a file that climbs out', over(basePlaybook, { target: { ...basePlaybook.target, file: '../README.md' } })],
  ['a file from the root', over(basePlaybook, { target: { ...basePlaybook.target, file: '/README.md' } })],
  ['an eligibility rule without a test', over(form, { eligibility: [{ fact: 'repository.stars', reason: 'Needs stars.' }] })],
  ['an eligibility rule on an unknown fact', over(form, { eligibility: [{ fact: 'repository.watchers', min: 1, reason: 'Needs watchers.' }] })],
  ['thirteen eligibility rules', over(form, { eligibility: Array.from({ length: 13 }, () => ({ fact: 'repository.stars', min: 1, reason: 'Stars.' })) })],
  ['seven requirements', over(form, { requires: Array.from({ length: 7 }, (_, i) => ({ destination: 'directory:other-' + i, state: 'listed' })) })],
  ['a requirement in an unknown state', over(form, { requires: [{ destination: 'directory:other', state: 'approved' }] })],
  ['a pull request without a target', over(basePlaybook, { target: undefined })],
  ['a pull request without its text', over(basePlaybook, { pullRequest: undefined })],
  ['a list without an entry template', over(basePlaybook, { entry: undefined })],
  ['a single-section list without its section', over(basePlaybook, { target: { ...basePlaybook.target, sections: 'single' } })],
  ['a single-section list with its section', over(basePlaybook, { target: { ...basePlaybook.target, sections: 'single', section: 'Tools' } })],
  ['an issue without its text', over(issue, { issue: undefined })], ['a form without its address', over(form, { form: undefined })],
  ['a registry without its API', over(registry, { registry: undefined })],
  ['a form that sends itself', over(form, { automation: 'automatic' })],
  ['an issue that sends itself', over(issue, { automation: 'automatic' })],
  ['an automatic playbook nobody read', over(basePlaybook, { verifiedAt: null })],
  ['a prepared playbook nobody read', over(form, { verifiedAt: null })],
  ['an automatic playbook that refuses generated text', over(basePlaybook, { policy: { generatedText: 'forbidden' } })],
  ['a GitHub id that names another repository', over(basePlaybook, { id: 'github:example-org/other-list' })],
  ['a GitHub id in capitals of its repository', over(basePlaybook, { target: { ...basePlaybook.target, repository: 'Example-Org/Awesome-Example' } })],
  ['a search on the own site', over(form, { search: { url: 'https://directory.example.com/search?q={{name|url}}' } })],
  ['a search on a subdomain', over(form, { search: { url: 'https://api.directory.example.com/find?q={{repositoryUrl|url}}' } })],
  ['a search on www of the site', over(form, { search: { url: 'https://www.directory.example.com/find?q={{name|url}}' } })],
  ['a search on another site', over(form, { search: { url: 'https://search.example.org/find?q={{name|url}}' } })],
  ['a search with a raw field', over(form, { search: { url: 'https://directory.example.com/search?q={{name}}' } })],
  ['a search without a field', over(form, { search: { url: 'https://directory.example.com/search' } })],
  ['a search whose field makes the host', over(form, { search: { url: 'https://{{name|url}}.directory.example.com/' } })],
  ['a search over http', over(form, { search: { url: 'http://directory.example.com/search?q={{name|url}}' } })],
  ['a search match by repository', over(form, { search: { url: 'https://directory.example.com/search?q={{name|url}}', match: 'href="/servers/{{fullName}}"' } })],
  ['a search match by name', over(form, { search: { url: 'https://directory.example.com/search?q={{name|url}}', match: '/servers/{{name}}' } })],
  ['a search match with a filter', over(form, { search: { url: 'https://directory.example.com/search?q={{name|url}}', match: '/servers/{{fullName|url}}' } })],
  ['a search match without a field', over(form, { search: { url: 'https://directory.example.com/search?q={{name|url}}', match: '/servers/pg-bridge' } })],
  ['a review time the destination publishes', over(form, { review: { days: 3, source: 'https://directory.example.com/rules', readAt: '2026-12-08' } })],
  ['a review time without its page', over(form, { review: { days: 3, readAt: '2026-12-08' } })],
  ['a review time of 366 days', over(form, { review: { days: 366, source: 'https://directory.example.com/rules', readAt: '2026-12-08' } })],
  ['throughput as measured', over(basePlaybook, { throughput: { mergedPullRequests90d: 0, openPullRequests: 4, measuredAt: '2026-12-01' } })],
  ['an open limit per author', over(basePlaybook, { pullRequest: { title: 'Add {{name}}', openLimitPerAuthor: 21 } })],
  ['two refusals across fields at once', over(form, { automation: 'automatic', verifiedAt: null, policy: { generatedText: 'forbidden' } })],
];

// Catalogues made of files on disk. The folder of each run stands as a mark in the sentences.
export const catalogues = [
  { note: 'shipped files sorted by path, then the operator files in the order given', shipped: { 'b/two.json': over(form, { id: 'directory:b' }),
    'a/one.json': over(form, { id: 'directory:a' }), 'a/Z.json': over(form, { id: 'directory:z' }) },
  operator: [['third.json', over(form, { id: 'directory:third' })], ['first.json', over(form, { id: 'directory:first' })]] },
  { note: 'blanks and empty names between the operator files', shipped: { 'one.json': form }, operator: [['x.json', over(form, { id: 'directory:x' })]], extra: ' , {x} ,, ' },
  { note: 'an id twice', shipped: { 'one.json': form, 'two.json': form } },
  { note: 'two refusals: an id twice and a requirement nobody defines', shipped: { 'one.json': over(form, { requires: [{ destination: 'directory:missing', state: 'listed' }] }),
    'two.json': over(form, { requires: [{ destination: 'directory:missing', state: 'listed' }] }) } },
  { note: 'two refusals: broken JSON before a file the schema refuses', shipped: { 'a.json': '{', 'b.json': over(form, { name: '' }) } },
  { note: 'a requirement nobody defines', shipped: { 'one.json': over(form, { requires: [{ destination: 'directory:missing', state: 'listed' }] }) } },
  { note: 'a requirement an operator file defines', shipped: { 'one.json': over(form, { requires: [{ destination: 'directory:operator', state: 'sent' }] }) },
    operator: [['operator.json', over(form, { id: 'directory:operator' })]] },
  { note: 'an operator file with a relative path', shipped: { 'one.json': form }, extra: 'relative.json' },
  { note: 'a file the schema refuses', shipped: { 'one.json': over(form, { name: '', automation: 'automatic' }) } },
  { note: 'broken JSON', shipped: { 'one.json': '{"schemaVersion": 1,' } },
  { note: 'files that are not JSON are left alone', shipped: { 'one.json': form, 'notes.md': '# Notes', 'two.JSON': over(form, { id: 'directory:upper' }) } },
];

export async function loadCatalogue(engine, catalogue) {
  const folder = await mkdtemp(join(tmpdir(), 'g29-catalogue-'));
  try {
    const shipped = join(folder, 'shipped');
    for (const [path, value] of Object.entries(catalogue.shipped)) {
      const file = join(shipped, path);
      await mkdir(join(file, '..'), { recursive: true });
      await writeFile(file, typeof value === 'string' ? value : JSON.stringify(value));
    }
    const operator = [];
    for (const [name, value] of catalogue.operator ?? []) {
      const file = join(folder, name);
      await writeFile(file, JSON.stringify(value));
      operator.push(file);
    }
    const extra = (catalogue.extra ?? '{x}').replace('{x}', operator.join(','));
    const marked = (text) => text.replaceAll(shipped, '<shipped>').replaceAll(folder, '<operator>').replaceAll('\\', '/');
    try {
      return { output: engine.loadDestinations(extra, shipped).map((playbook) => playbook.id) };
    } catch (error) {
      return { error: marked(error.message) };
    }
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}

// Exactly at the edge of staleness and one moment after, for the usual 60 days and for 30.
export const staleness = [
  [over(basePlaybook, { staleAfterDays: 60 }), '2027-02-05T00:00:00.000Z'], [over(basePlaybook, { staleAfterDays: 60 }), '2027-02-05T00:00:00.001Z'],
  [over(basePlaybook, { staleAfterDays: 30 }), '2027-01-06T00:00:00.000Z'], [over(basePlaybook, { staleAfterDays: 30 }), '2027-01-06T00:00:00.001Z'],
  [over(basePlaybook, { staleAfterDays: 60 }), '2026-12-06T00:00:00.000Z'], [over(form, { staleAfterDays: 60 }), '2027-03-01T00:00:00.000Z'],
  [over(form, { verifiedAt: null, staleAfterDays: 60 }), '2026-12-08T00:00:00.000Z'],
  [over(basePlaybook, { automation: 'closed', staleAfterDays: 60 }), '2027-03-01T00:00:00.000Z'],
  [over(form, { verifiedAt: '2026-13-45', staleAfterDays: 60 }), '2030-01-01T00:00:00.000Z'],
];

export const slugs = ['Pg Bridge', 'Éclair Notes', 'Café', 'naïve-Ölçer', '数据桥', '🚀 Rocket', '  --Trim--  ', 'a'.repeat(100),
  'A'.repeat(79) + '-b', 'ǅemal', 'ﬁle', 'Ⅻ Kings', 'x__y..z', 'ß strasse', '', '1Password', 'İstanbul'];

export const repositories = ['https://github.com/example-org/pg-bridge', 'https://www.github.com/example-org/pg-bridge',
  'https://github.com/example-org/pg-bridge.git', 'https://github.com/example-org/pg-bridge/', 'https://GITHUB.com/Example-Org/Pg.Bridge',
  'https://github.com/example-org/pg-bridge.git/', 'https://github.com/example-org/.', 'https://github.com/example-org/..',
  'https://github.com/' + 'o'.repeat(39) + '/r', 'https://github.com/' + 'o'.repeat(40) + '/r', 'https://github.com/-org/r',
  'http://github.com/example-org/pg-bridge', 'https://github.com/example-org/pg-bridge/tree/main', 'https://github.com/example-org',
  'https://github.com/example-org/pg-bridge?tab=readme', 'https://gitlab.com/example-org/pg-bridge', null, '', 'https://github.com/a/b.git.git'];

const profile = { name: 'Pg Bridge', summary: 'Reads PostgreSQL.', description: 'A server.', websiteUrl: 'https://pg-bridge.example.com',
  repositoryUrl: 'https://github.com/example-org/pg-bridge', license: 'MIT' };
export const profiles = [profile, { ...profile, websiteUrl: null }, { ...profile, repositoryUrl: null }, { ...profile, websiteUrl: null, repositoryUrl: null },
  { ...profile, name: 'Pg "Bridge" & Co/#1?', summary: 'Line\nbreak, "quotes" and \\ slash.', license: null },
  { ...profile, name: '数据桥', repositoryUrl: 'https://github.com/Example-Org/Shu.Ju' }];

export const templates = ['[{{name}}]({{url}}) - {{summary}}', '{{ name }} {{name|json}} {{name|url}}', '{"n": {{summary|json}}, "l": {{license|json}}}',
  '{{fullName}} {{owner}} {{repo}} {{slug}} {{category}} {{websiteUrl}} {{repositoryUrl}} {{description}}', '{{homepage}}', '{{ name | json }}',
  'no fields at all', '{{name|upper}}'];

export const paths = ['data/{{slug}}.yml', 'data/{{category}}/{{slug}}.yaml', '{{slug}}/agent.json', 'servers/{{slug}}/server.yaml',
  '{{category}}.md', 'x/{{name}}.json'];
export const categories = ['databases', '', '../x', '..', '.', 'a/b', 'a\\b', 'Developer Tools', '数据'];

const facts = { createdAt: '2026-01-10T00:00:00Z', stars: 50, forks: 2, license: 'MIT', archived: false, releaseCount: 1,
  firstReleaseAt: '2026-06-01T00:00:00Z', pushedAt: '2026-12-01T12:00:00Z' };
const rule = (fact, test) => ({ fact, ...test, reason: 'Rule on ' + fact + '.' });
export const eligibilityRules = [
  [rule('repository.stars', { min: 50 })], [rule('repository.stars', { min: 51 })], [rule('repository.stars', { max: 49 })],
  [rule('repository.ageDays', { min: 339 })], [rule('repository.ageDays', { min: 340 })], [rule('repository.ageDays', { min: 341 })],
  [rule('repository.firstReleaseAgeDays', { min: 197 })], [rule('repository.firstReleaseAgeDays', { min: 365 })],
  [rule('repository.lastPushDays', { max: 13 })], [rule('repository.lastPushDays', { max: 14 })],
  [rule('repository.license', { present: true })], [rule('repository.license', { present: false })],
  [rule('repository.license', { equals: 'MIT' })], [rule('repository.archived', { equals: false })],
  [rule('profile.openSource', { equals: true })], [rule('repository.releaseCount', { min: 1, present: true })],
  [rule('repository.forks', { present: true, max: 1 })], [rule('repository.ageDays', { present: true })],
  [rule('repository.stars', { min: 10 }), rule('repository.ageDays', { min: 400 }), rule('repository.license', { present: true })],
];
export const factSources = [
  { repository: facts, openSource: true },
  { repository: { ...facts, license: '', stars: 0, forks: 0, releaseCount: null, firstReleaseAt: null, archived: null }, openSource: false },
  { repository: null, openSource: null },
  { repository: { ...facts, createdAt: '2026-12-15T23:59:59Z', pushedAt: '2026-12-15T09:00:00Z' }, openSource: true },
];
export const eligibilityMoment = '2026-12-15T09:00:00.000Z';
