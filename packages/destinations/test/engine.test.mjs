import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import {
  checkEligibility, effectiveAutomation, findExisting, insertEntry, listSections, loadDestinations, playbookSchema,
  githubRepository, prepareSubmission, entryValues, render, searchAddress, searchMatch, entryWithSummary, summaryMaxLength,
} from '../dist/index.js';

const playbook = (overrides = {}) => ({
  schemaVersion: 1, id: 'github:example/awesome-example', revision: 3, kind: 'curated-list', name: 'Awesome Example',
  url: 'https://github.com/example/awesome-example', topics: ['databases'], accepts: ['mcp-server', 'library'],
  method: 'github-pull-request', automation: 'automatic',
  target: { layout: 'markdown-list', repository: 'example/awesome-example', file: 'README.md', sections: 'by-heading', ordering: 'alphabetical' },
  entry: { template: '[{{name}}]({{repositoryUrl}}) - {{summary}}', summaryMaxLength: 80 },
  pullRequest: { title: 'Add {{name}}' },
  eligibility: [{ fact: 'repository.stars', min: 50, reason: 'The list accepts projects with at least 50 stars.' }],
  policy: { generatedText: 'allowed', checklist: ['End the description with a period.'] },
  verifiedAt: '2026-12-07', staleAfterDays: 60,
  ...overrides,
});
const profile = {
  kind: 'mcp-server', name: 'Pg Bridge', summary: 'Query PostgreSQL from any MCP client.', description: 'A server.',
  websiteUrl: null, repositoryUrl: 'https://github.com/acme/pg-bridge', license: 'MIT',
};
const facts = (overrides = {}) => ({
  openSource: true,
  repository: { createdAt: '2026-06-01T00:00:00Z', stars: 120, forks: 4, license: 'MIT', archived: false, releaseCount: 3,
    firstReleaseAt: '2026-07-01T00:00:00Z', pushedAt: '2026-12-01T00:00:00Z', ...overrides },
});
const now = new Date('2026-12-07T12:00:00Z');
const readme = [
  '# Awesome Example', '', '## Contents', '', '- [Databases](#databases)', '- [Search](#search)', '',
  '## Databases', '', '- [Alpha DB](https://github.com/a/alpha) - First.', '  - [Alpha plugin](https://github.com/a/plugin) - Nested.',
  '- [Quartz](https://github.com/q/quartz) - Last.', '', '```', '- [Zed](https://github.com/z/zed) - Inside a code block.', '```', '',
  '## Search', '', '* [Beacon](https://github.com/b/beacon) - Search.', '',
].join('\n');

test('schema refuses unsafe or malformed playbooks', () => {
  const rejects = (value) => assert.equal(playbookSchema.safeParse(value).success, false);
  assert.equal(playbookSchema.safeParse(playbook()).success, true);
  rejects(playbook({ verifiedAt: null }));
  rejects(playbook({ policy: { generatedText: 'forbidden', checklist: [] } }));
  rejects(playbook({ entry: { template: '- [{{name}}]({{url}})', summaryMaxLength: 80 } }));
  rejects(playbook({ entry: { template: '[{{name}}]({{homepage}})', summaryMaxLength: 80 } }));
  rejects(playbook({ id: 'github:other/list' }));
  rejects(playbook({ method: 'web-form', automation: 'automatic' }));
  rejects(playbook({ target: { ...playbook().target, sections: 'single' } }));
  const review = { days: 3, source: 'https://lists.example.com/contributing', readAt: '2026-12-08' };
  assert.equal(playbookSchema.safeParse(playbook({ review })).success, true);
  rejects(playbook({ review: { days: 3, readAt: '2026-12-08' } }));
  rejects(playbook({ review: { ...review, days: -1 } }));
  rejects(playbook({ review: { ...review, source: 'http://lists.example.com/contributing' } }));
});

test('catalog loading rejects duplicates, unknown prerequisites and relative operator files', () => {
  const folder = mkdtempSync(join(tmpdir(), 'pinler-destinations-'));
  writeFileSync(join(folder, 'a.json'), JSON.stringify(playbook()));
  assert.equal(loadDestinations('', folder).length, 1);
  const extra = join(mkdtempSync(join(tmpdir(), 'pinler-operator-')), 'extra.json');
  writeFileSync(extra, JSON.stringify(playbook()));
  assert.throws(() => loadDestinations(extra, folder), /Duplicate destination ID/);
  writeFileSync(extra, JSON.stringify(playbook({ id: 'github:example/b', target: { ...playbook().target, repository: 'example/b' },
    requires: [{ destination: 'directory:missing', state: 'listed' }] })));
  assert.throws(() => loadDestinations(extra, folder), /unknown destination/);
  assert.throws(() => loadDestinations('relative.json', folder), /absolute paths/);
});

test('a stale automatic playbook is only prepared for the person', () => {
  const parsed = playbookSchema.parse(playbook({ verifiedAt: '2026-09-01' }));
  assert.equal(effectiveAutomation(parsed, now), 'prepared');
  assert.equal(effectiveAutomation(playbookSchema.parse(playbook()), now), 'automatic');
});

test('entries go alphabetically under their heading, after nested lines, ignoring code blocks', () => {
  const sections = listSections(readme).map((section) => [section.heading, section.items]);
  assert.deepEqual(sections, [['Contents', 2], ['Databases', 2], ['Search', 1]]);
  const middle = insertEntry(readme, '[Pg Bridge](https://github.com/acme/pg-bridge) - Query.', { section: 'Databases', ordering: 'alphabetical', sortKey: 'Pg Bridge' });
  assert.equal(middle.line, 12);
  assert.equal(middle.before, '  - [Alpha plugin](https://github.com/a/plugin) - Nested.');
  assert.equal(middle.after, '- [Quartz](https://github.com/q/quartz) - Last.');
  const last = insertEntry(readme, '[Zulu](https://github.com/z/zulu) - Z.', { section: 'databases', ordering: 'alphabetical', sortKey: 'Zulu' });
  assert.equal(last.after, '');
  assert.equal(last.before, '- [Quartz](https://github.com/q/quartz) - Last.');
  const star = insertEntry(readme, '[Atlas](https://github.com/a/atlas) - A.', { section: 'Search', ordering: 'append', sortKey: 'Atlas' });
  assert.equal(star.text, '* [Atlas](https://github.com/a/atlas) - A.');
  assert.throws(() => insertEntry(readme, 'x', { section: 'Missing', ordering: 'append', sortKey: 'x' }), /no section named "Missing"/);
});

test('a fence closes only on its own marker, a loose entry keeps its paragraphs and an empty section is refused', () => {
  const fenced = ['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.', '', '````', '```', '- [Inside](https://github.com/i/inside) - Code.',
    '```', '## Not a heading', '````', '', '~~~', '```', '~~~', '- [Omega](https://github.com/o/omega) - O.', ''].join('\n');
  assert.deepEqual(listSections(fenced).map((section) => [section.heading, section.items]), [['Tools', 2]]);
  const zeta = insertEntry(fenced, '[Zeta](https://github.com/z/zeta) - Z.', { section: 'Tools', ordering: 'alphabetical', sortKey: 'Zeta' });
  assert.equal(zeta.before, '- [Omega](https://github.com/o/omega) - O.');
  const loose = ['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.', '', '  More about Alpha.', '', '  ```sh', '  npx alpha', '',
    '  ```', '', 'Text after the list.', ''].join('\n');
  const appended = insertEntry(loose, '[Beta](https://github.com/b/beta) - B.', { section: 'Tools', ordering: 'append', sortKey: 'Beta' });
  assert.deepEqual([appended.line, appended.before, appended.after], [11, '  ```', '']);
  const empty = ['## Tools', '', 'Nothing here yet.', '', '## Other', '', '- [A](https://github.com/a/a) - A.', ''].join('\n');
  assert.throws(() => insertEntry(empty, 'x', { section: 'Tools', ordering: 'append', sortKey: 'x' }), /no entries yet/);
});

test('a rewritten entry keeps to the room the list gives a summary', () => {
  const parsed = playbookSchema.parse(playbook());
  const file = { branch: 'main', sha: 'abc123', content: readme };
  const frame = '[Pg Bridge](https://github.com/acme/pg-bridge) - ';
  const fits = prepareSubmission({ playbook: parsed, profile, facts: facts(), section: 'Databases', file, entry: frame + 'x'.repeat(80), now });
  assert.deepEqual(fits.problems, []);
  const long = prepareSubmission({ playbook: parsed, profile, facts: facts(), section: 'Databases', file, entry: frame + 'x'.repeat(81), now });
  assert.deepEqual(long.problems.map((problem) => problem.code), ['entry-too-long']);
  assert.match(long.problems[0].message, new RegExp('up to ' + (frame.length + 80) + ' characters'));
});

test('an entry that spans lines is refused', () => {
  const parsed = playbookSchema.parse(playbook());
  const file = { branch: 'main', sha: 'abc123', content: readme };
  const split = prepareSubmission({ playbook: parsed, profile, facts: facts(), section: 'Databases', file, entry: 'One line\n- [Second](https://example.com)', now });
  assert.deepEqual([split.problems.map((problem) => problem.code), split.change.line], [['invalid-entry'], null]);
  const summary = prepareSubmission({ playbook: parsed, profile: { ...profile, summary: 'First line.\r\nSecond line.' }, facts: facts(), section: 'Databases', file, now });
  assert.deepEqual(summary.problems.map((problem) => problem.code), ['invalid-entry']);
});

test('insertion keeps Windows line endings', () => {
  const result = insertEntry(readme.replaceAll('\n', '\r\n'), '[Pg Bridge](https://github.com/acme/pg-bridge) - Q.', { section: 'Databases', ordering: 'alphabetical', sortKey: 'Pg Bridge' });
  assert.equal(result.content.split('\r\n').length, readme.split('\n').length + 1);
  assert.equal(result.content.includes('\n- [Pg'), true);
  assert.equal(/[^\r]\n/.test(result.content), false);
});

test('existing entries are found by repository, website or exact name', () => {
  const list = '- [Pg Bridge Fork](https://github.com/acme/pg-bridge-fork)\n- [Other](https://GitHub.com/Acme/pg-bridge.git) - Old URL.\n- [pg bridge](https://pg.example.com)';
  assert.deepEqual(findExisting(list, profile).map((match) => match.line), [2, 3]);
  assert.deepEqual(findExisting(list, { ...profile, name: 'Nothing', repositoryUrl: 'https://github.com/acme/pg' }), []);
});

test('eligibility names what is missing and the date an age rule is met', () => {
  const parsed = playbookSchema.parse(playbook({ eligibility: [
    { fact: 'repository.stars', min: 50, reason: 'Needs 50 stars.' },
    { fact: 'repository.ageDays', min: 365, reason: 'Needs a repository at least a year old.' },
    { fact: 'repository.license', present: true, reason: 'Needs a licence.' },
    { fact: 'repository.releaseCount', min: 1, reason: 'Needs a release.' },
  ] }));
  const result = checkEligibility(parsed, facts({ stars: 10, license: null, releaseCount: null }), now);
  assert.equal(result.eligible, false);
  assert.deepEqual(result.unmet.map((rule) => [rule.reason, rule.qualifiesOn]), [
    ['Needs 50 stars.', null], ['Needs a repository at least a year old.', '2027-06-01'], ['Needs a licence.', null],
  ]);
  assert.deepEqual(result.unknown.map((rule) => rule.fact), ['repository.releaseCount']);
});

test('preparation yields the exact change, its problems and a hash bound to the content', () => {
  const parsed = playbookSchema.parse(playbook());
  const file = { branch: 'main', sha: 'abc123', content: readme };
  const ready = prepareSubmission({ playbook: parsed, profile, facts: facts(), section: 'Databases', file, now });
  assert.deepEqual(ready.problems, []);
  assert.equal(ready.change.entry, '- [Pg Bridge](https://github.com/acme/pg-bridge) - Query PostgreSQL from any MCP client.');
  assert.deepEqual([ready.change.line, ready.change.branch, ready.change.base?.sha], [12, 'pinler/add-pg-bridge', 'abc123']);
  assert.equal(ready.change.pullRequest.title, 'Add Pg Bridge');
  assert.match(ready.hash, /^[a-f0-9]{64}$/);
  assert.equal(ready.write.path, 'README.md');
  const written = ready.write.content.split('\n');
  assert.equal(written[11], ready.change.entry);
  assert.equal(written.length, readme.split('\n').length + 1);
  const edited = prepareSubmission({ playbook: parsed, profile, facts: facts(), section: 'Databases', file, entry: '[Pg Bridge](https://github.com/acme/pg-bridge) - Query PostgreSQL.', now });
  assert.notEqual(edited.hash, ready.hash);
  const blocked = prepareSubmission({ playbook: parsed, profile: { ...profile, summary: 'x'.repeat(90) }, facts: facts({ stars: 3 }), section: null,
    file: { ...file, content: readme + '\n- [Pg Bridge](https://github.com/acme/pg-bridge) - Already here.\n' }, now });
  assert.deepEqual(blocked.problems.map((problem) => problem.code).sort(), ['duplicate', 'entry-too-long', 'ineligible', 'section-required']);
  const missing = prepareSubmission({ playbook: parsed, profile, facts: facts(), section: 'Databases', file: null, now });
  assert.deepEqual(missing.problems.map((problem) => problem.code), ['file-unavailable']);
  assert.equal(missing.write, null);
});

test('disclosure, forbidden text and one file per entry', () => {
  const disclose = playbookSchema.parse(playbook({ policy: { generatedText: 'disclose', checklist: [] } }));
  const disclosed = prepareSubmission({ playbook: disclose, profile, facts: facts(), section: 'Databases', file: { branch: 'main', sha: 's', content: readme }, now });
  assert.match(disclosed.change.pullRequest.body, /reviewed by the author before sending/);
  const perFile = playbookSchema.parse(playbook({
    automation: 'prepared', entry: undefined,
    target: { layout: 'file-per-entry', repository: 'example/awesome-example', path: 'servers/{{slug}}.json', content: '{"name": {{name|json}}, "url": {{repositoryUrl|json}}}' },
    policy: { generatedText: 'forbidden', checklist: [] },
  }));
  const prepared = prepareSubmission({ playbook: perFile, profile: { ...profile, name: 'Pg "Bridge"' }, facts: facts(), section: null, file: null, pathExists: true, now });
  assert.equal(prepared.change.file, 'servers/pg-bridge.json');
  assert.deepEqual(prepared.write, { path: 'servers/pg-bridge.json', content: prepared.change.content });
  assert.deepEqual(JSON.parse(prepared.change.content), { name: 'Pg "Bridge"', url: 'https://github.com/acme/pg-bridge' });
  assert.deepEqual(prepared.problems.map((problem) => problem.code), ['duplicate']);
  assert.ok(prepared.change.checklist.some((item) => item.includes('refuses generated text')));
});

test('an entry file stays inside the folder its list names', () => {
  const byCategory = playbookSchema.parse(playbook({
    automation: 'prepared', entry: undefined,
    target: { layout: 'file-per-entry', repository: 'example/awesome-example', path: 'data/{{category}}/{{slug}}.yaml', content: 'name: {{name|json}}' },
  }));
  const prepare = (section) => prepareSubmission({ playbook: byCategory, profile, facts: facts(), section, file: null, now });
  assert.equal(prepare('databases').change.file, 'data/databases/pg-bridge.yaml');
  assert.deepEqual(prepare('databases').problems, []);
  for (const section of ['../../x', '..', 'a/b', 'a\\b']) {
    const refused = prepare(section);
    assert.equal(refused.change.file, null, section);
    assert.deepEqual(refused.problems.map((problem) => problem.code), ['invalid-path'], section);
  }
  assert.deepEqual(prepare(null).problems.map((problem) => problem.code), ['section-required']);
  assert.equal(githubRepository('https://github.com/acme/..'), null);
  assert.equal(githubRepository('https://github.com/acme/.'), null);
  assert.deepEqual(githubRepository('https://github.com/acme/pg-bridge.git'), { owner: 'acme', repo: 'pg-bridge' });
});

test('outside a Markdown list, a rewritten entry is the summary that destination shows', () => {
  const issue = playbookSchema.parse(playbook({
    method: 'github-issue', automation: 'prepared', target: undefined, entry: undefined, pullRequest: undefined,
    issue: { repository: 'example/awesome-example', title: 'Add {{name}}', body: '{{name}}: {{summary}} {{repositoryUrl}}' },
  }));
  const perFile = playbookSchema.parse(playbook({
    automation: 'prepared', entry: undefined,
    target: { layout: 'file-per-entry', repository: 'example/awesome-example', path: 'servers/{{slug}}.json',
      content: '{"name": {{name|json}}, "summary": {{summary|json}}}' },
  }));
  const form = playbookSchema.parse(playbook({
    id: 'directory:example', kind: 'directory', url: 'https://directory.example.com', method: 'web-form', automation: 'prepared',
    target: undefined, entry: undefined, pullRequest: undefined, form: { url: 'https://directory.example.com/submit' },
  }));
  const prepare = (parsed, entry) => prepareSubmission({ playbook: parsed, profile, facts: facts(), section: null, file: null, entry, now });
  // Approvals name these hashes, so drafts without their own summary must keep the hash they had before.
  const unchanged = {
    issue: '108cdeaa0e202db0702a091a12c9c6efd79bc1e50c716220ede9d5986c294a3d',
    perFile: '8d6d311188e54fcbd2fa822a31a489ec2de3001021184a50a1bd8219a33a633d',
    form: '60b89a8a02bf56c437e6aba2265a5a3c5526e7b2a6e1b16117e152cf4797adea',
  };
  for (const [name, parsed] of Object.entries({ issue, perFile, form })) {
    const generated = prepare(parsed, null);
    assert.equal(generated.hash, unchanged[name], name);
    assert.equal('summary' in generated.change, false, name);
  }
  const own = 'Read-only PostgreSQL queries for MCP clients.';
  const issued = prepare(issue, own);
  assert.equal(issued.change.summary, own);
  assert.equal(issued.change.issue.body, 'Pg Bridge: ' + own + ' https://github.com/acme/pg-bridge');
  assert.notEqual(issued.hash, unchanged.issue);
  const filed = prepare(perFile, own);
  assert.deepEqual(JSON.parse(filed.change.content), { name: 'Pg Bridge', summary: own });
  assert.equal(filed.write.content, filed.change.content);
  assert.equal(filed.change.pullRequest.body, 'Adds Pg Bridge: ' + own);
  assert.equal(prepare(form, own).change.summary, own);
  const refusing = playbookSchema.parse({ ...form, policy: { generatedText: 'forbidden', checklist: [] } });
  assert.ok(prepare(refusing, null).change.checklist.includes(
    'This destination refuses generated text. The entry uses only the words in your product profile.'));
  assert.ok(prepare(refusing, own).change.checklist.includes('This destination refuses generated text. Write its summary in your own words.'));
  const listed = prepareSubmission({ playbook: playbookSchema.parse(playbook()), profile, facts: facts(), section: 'Databases',
    file: { branch: 'main', sha: 'abc123', content: readme }, entry: '[Pg Bridge](https://github.com/acme/pg-bridge) - ' + own, now });
  assert.equal(listed.change.entry, '- [Pg Bridge](https://github.com/acme/pg-bridge) - ' + own);
  assert.equal('summary' in listed.change, false);
  assert.equal(listed.change.pullRequest.body, 'Adds Pg Bridge: Query PostgreSQL from any MCP client.');
});

test('a search address places profile fields only URL-encoded', () => {
  const directory = (search) => playbook({
    id: 'directory:example', kind: 'directory', url: 'https://directory.example.com', method: 'web-form', automation: 'prepared',
    target: undefined, entry: undefined, pullRequest: undefined, form: { url: 'https://directory.example.com/submit' }, search,
  });
  const parsed = playbookSchema.parse(directory({ url: 'https://directory.example.com/search?q={{name|url}}' }));
  const address = searchAddress(parsed.search.url, { ...profile, name: 'Pg Bridge & Co/#1' });
  assert.equal(address, 'https://directory.example.com/search?q=Pg%20Bridge%20%26%20Co%2F%231');
  const refused = [
    'https://directory.example.com/search?q={{name}}',
    'http://directory.example.com/search?q={{name|url}}',
    'https://directory.example.com/search',
    'https://directory.example.com/search?q={{secret|url}}',
    'https://{{name|url}}',
    'https://search.example.org/directory?q={{name|url}}',
    'https://notdirectory.example.com/search?q={{name|url}}',
  ];
  for (const url of refused) assert.equal(playbookSchema.safeParse(directory({ url })).success, false, url);
  assert.ok(playbookSchema.safeParse(directory({ url: 'https://api.directory.example.com/search?q={{repositoryUrl|url}}' })).success);
  const input = { playbook: parsed, profile, facts: facts(), section: null, file: null, now };
  const unlisted = prepareSubmission(input);
  const listed = prepareSubmission({ ...input, listedInSearch: true });
  assert.deepEqual(listed.problems.slice(unlisted.problems.length), [{ code: 'duplicate',
    message: 'Awesome Example already shows this product in its search.' }]);
  assert.equal(listed.hash, unlisted.hash, 'what the search shows stays out of the approved content');
  assert.equal(render('{{name}} - {{summary|json}}', { ...entryValues(profile) }), 'Pg Bridge - "Query PostgreSQL from any MCP client."');
});

test('a search match names the product by its repository or website only', () => {
  const search = (match) => playbook({
    id: 'directory:example', kind: 'directory', url: 'https://directory.example.com', method: 'web-form', automation: 'prepared',
    target: undefined, entry: undefined, pullRequest: undefined, form: { url: 'https://directory.example.com/submit' },
    search: { url: 'https://directory.example.com/search?q={{name|url}}', match },
  });
  const parsed = playbookSchema.parse(search('href="/servers/{{fullName}}"'));
  assert.equal(searchMatch(parsed.search.match, profile), 'href="/servers/acme/pg-bridge"');
  assert.equal(searchMatch(parsed.search.match, { ...profile, repositoryUrl: null }), null, 'a missing field matches nothing');
  assert.equal(searchMatch('{{websiteUrl}}', profile), null);
  for (const match of ['/servers/{{name}}', '/servers/{{slug}}', '/servers/{{fullName|url}}', '/servers/pg-bridge', '{{secret}}']) {
    assert.equal(playbookSchema.safeParse(search(match)).success, false, match);
  }
});

test('an entry for the MCP registry carries the server file fields the profile gives', () => {
  const registry = playbookSchema.parse({
    schemaVersion: 1, id: 'registry:modelcontextprotocol', revision: 1, kind: 'registry', name: 'Official MCP Registry',
    url: 'https://registry.modelcontextprotocol.io', topics: ['mcp'], accepts: ['mcp-server'], method: 'registry-api',
    automation: 'automatic', registry: { api: 'mcp-registry' }, policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07',
  });
  const prepare = (overrides = {}) => prepareSubmission({ playbook: registry, profile: { ...profile, websiteUrl: 'https://pg-bridge.example.com' },
    facts: facts(), section: null, file: null, now, ...overrides });
  const ready = prepare();
  assert.deepEqual(ready.problems, []);
  assert.deepEqual([ready.change.file, ready.change.entry], ['server.json', 'Query PostgreSQL from any MCP client.']);
  assert.deepEqual(ready.change.registry, { api: 'mcp-registry', name: 'io.github.acme/pg-bridge' });
  const server = JSON.parse(ready.change.content);
  assert.equal(server.name, 'io.github.acme/pg-bridge');
  assert.equal(server.description, 'Query PostgreSQL from any MCP client.');
  assert.deepEqual(server.repository, { url: 'https://github.com/acme/pg-bridge', source: 'github' });
  assert.equal(server.websiteUrl, 'https://pg-bridge.example.com');
  assert.deepEqual(prepare({ entry: 'x'.repeat(101) }).problems.map(problem => problem.code), ['entry-too-long']);
  assert.deepEqual(prepare({ pathExists: true }).problems.map(problem => problem.code), ['duplicate']);
  const unnamed = prepare({ profile: { ...profile, repositoryUrl: null } });
  assert.deepEqual(unnamed.problems.map(problem => problem.code), ['missing-field']);
  assert.deepEqual([unnamed.change.content, unnamed.change.registry], [null, undefined]);
  const list = prepareSubmission({ playbook: playbookSchema.parse(playbook()), profile, facts: facts(), section: 'Databases',
    file: { branch: 'main', sha: 'abc123', content: readme }, now });
  assert.equal('registry' in list.change, false);
  const described = prepare({ entry: 'Read-only PostgreSQL queries for MCP clients.' });
  assert.equal(JSON.parse(described.change.content).description, 'Read-only PostgreSQL queries for MCP clients.');
  assert.equal('summary' in described.change, false, 'a registry takes the written entry as its description only');
});

test('a written summary takes the limit and the place each destination gives it', () => {
  const list = playbookSchema.parse(playbook({ automation: 'prepared' }));
  const form = playbookSchema.parse(playbook({
    id: 'directory:example', kind: 'directory', url: 'https://directory.example.com', method: 'web-form', automation: 'prepared',
    target: undefined, entry: undefined, pullRequest: undefined, form: { url: 'https://directory.example.com/submit' },
  }));
  const registry = playbookSchema.parse({
    schemaVersion: 1, id: 'registry:modelcontextprotocol', revision: 1, kind: 'registry', name: 'Official MCP Registry',
    url: 'https://registry.modelcontextprotocol.io', topics: ['mcp'], accepts: ['mcp-server'], method: 'registry-api',
    automation: 'automatic', registry: { api: 'mcp-registry' }, policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07',
  });
  assert.deepEqual([summaryMaxLength(list), summaryMaxLength(form), summaryMaxLength(registry)], [80, null, 100]);
  const summary = 'Runs read-only SQL for agents.';
  const line = entryWithSummary(list, profile, summary, 'Databases');
  assert.equal(line, '[Pg Bridge](https://github.com/acme/pg-bridge) - Runs read-only SQL for agents.');
  assert.equal(entryWithSummary(form, profile, summary, null), summary);
  assert.equal(entryWithSummary(registry, profile, summary, null), summary);
  const prepared = prepareSubmission({ playbook: list, profile, facts: facts(), section: 'Databases', file: { content: readme,
    branch: 'main', sha: 'abc' }, entry: line, now });
  assert.equal(prepared.change.entry, '- ' + line);
  assert.deepEqual(prepared.problems.filter(problem => problem.code === 'entry-too-long'), []);
});

test('the offline catalog supplies the supported destinations in historical order', () => {
  const rows = loadDestinations('');
  assert.equal(rows.length, 98);
  assert.equal(new Set(rows.map(({ id }) => id)).size, rows.length);
  assert.equal(rows[0].id, 'github:0xnyk/awesome-hermes-agent');
  for (const id of ['directory:ai-agents-list', 'directory:dang-ai', 'platform:twelve-tools']) {
    const entry = rows.find(row => row.id === id);
    assert.equal(entry?.revision, 2, id);
    assert.equal(entry?.automation, 'prepared', id);
  }
});
