import assert from 'node:assert/strict';
import { test } from 'node:test';
import { agentSteps, manualLink, onSite, receiptFor, sameReceipt } from '../dist/submission-handoff.js';

const base = {
  destinationId: 'github:example-org/awesome-example', destinationRevision: 1, method: 'github-pull-request', automation: 'prepared',
  repository: 'example-org/awesome-example', base: { branch: 'main', sha: 'blob-1' }, branch: 'pinler/add-pg-bridge',
  file: 'README.md', entry: '- [Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL.', line: 6,
  before: '- [Alpha DB](https://github.com/a/alpha) - First.', after: '- [Quartz](https://github.com/q/quartz) - Last.',
  section: 'Databases', content: null, pullRequest: { title: 'Add Pg Bridge', body: 'Adds Pg Bridge.' }, issue: null, form: null,
  checklist: [],
};

test('the by-hand link opens the right GitHub page', () => {
  assert.equal(manualLink(base), 'https://github.com/example-org/awesome-example/edit/main/README.md');
  const file = { ...base, file: 'servers/pg-bridge.json', content: '{"name": "Pg Bridge"}', entry: null, line: null };
  const link = new URL(manualLink(file));
  assert.equal(link.origin + link.pathname, 'https://github.com/example-org/awesome-example/new/main/servers/');
  assert.equal(link.searchParams.get('filename'), 'pg-bridge.json');
  assert.equal(link.searchParams.get('value'), '{"name": "Pg Bridge"}');
  const issue = { ...base, method: 'github-issue', repository: null, file: null, base: null,
    issue: { repository: 'example-org/servers', title: 'Add Pg Bridge', body: 'Query PostgreSQL.', form: 'submit.yml' } };
  const issueLink = new URL(manualLink(issue));
  assert.equal(issueLink.pathname, '/example-org/servers/issues/new');
  assert.equal(issueLink.searchParams.get('template'), 'submit.yml');
  assert.equal(issueLink.searchParams.get('body'), 'Query PostgreSQL.');
  const long = { ...issue, issue: { ...issue.issue, body: 'x'.repeat(9000) } };
  assert.equal(manualLink(long), 'https://github.com/example-org/servers/issues/new');
  assert.equal(manualLink({ ...base, method: 'web-form', form: { url: 'https://directory.example.com/submit' } }),
    'https://directory.example.com/submit');
  assert.equal(manualLink({ ...base, method: 'registry-api', repository: null, file: null, base: null }), null);
  assert.equal(manualLink({ ...base, file: 'docs/C# tools?.md' }),
    'https://github.com/example-org/awesome-example/edit/main/docs/C%23%20tools%3F.md');
  const spaced = new URL(manualLink({ ...file, file: 'my servers/pg-bridge.json' }));
  assert.equal(spaced.pathname, '/example-org/awesome-example/new/main/my%20servers/');
});

test('a recorded address must belong to the destination', () => {
  assert.deepEqual(receiptFor(base, 'https://github.com/example-org/awesome-example/pull/42'),
    { kind: 'pull-request', url: 'https://github.com/example-org/awesome-example/pull/42', number: 42 });
  assert.equal(typeof receiptFor(base, 'https://github.com/example-org/awesome-example-fork/pull/42'), 'string');
  assert.equal(typeof receiptFor(base, 'https://github.com/example-org/awesome-example/issues/42'), 'string');
  assert.equal(typeof receiptFor(base, 'https://github.com/example-org/awesome-example/pull/42/files'), 'string');
  assert.equal(typeof receiptFor(base, 'http://github.com/example-org/awesome-example/pull/42'), 'string');
  const issue = { ...base, method: 'github-issue', issue: { repository: 'example-org/servers', title: 't', body: 'b', form: null } };
  assert.deepEqual(receiptFor(issue, 'https://github.com/Example-Org/servers/issues/9/'),
    { kind: 'issue', url: 'https://github.com/example-org/servers/issues/9', number: 9 });
  const recorded = receiptFor(base, 'https://github.com/example-org/awesome-example/pull/42');
  assert.equal(sameReceipt(recorded, receiptFor(base, 'https://github.com/EXAMPLE-ORG/awesome-example/pull/42/')), true);
  assert.equal(sameReceipt(recorded, receiptFor(base, 'https://github.com/example-org/awesome-example/pull/43')), false);
  const form = { ...base, method: 'web-form', form: { url: 'https://directory.example.com/submit' } };
  assert.equal(receiptFor(form, 'https://directory.example.com/tools/pg-bridge').kind, 'form');
  assert.equal(typeof receiptFor(form, 'javascript:alert(1)'), 'string');
  const site = 'https://www.directory.example.com';
  assert.deepEqual(receiptFor(form, 'https://directory.example.com/tools/pg-bridge', site),
    { kind: 'listing', url: 'https://directory.example.com/tools/pg-bridge' });
  assert.equal(receiptFor(form, 'https://forms.example.org/thanks/pg-bridge', site).kind, 'form');
  assert.equal(receiptFor(form, 'https://directory.example.com/submit/?sent=1#thanks', site).kind, 'form',
    'the form answering on its own page is a confirmation');
  const issueForm = { ...form, form: { url: 'https://github.com/example-org/servers/issues/4' } };
  const comment = 'https://github.com/example-org/servers/issues/4#issuecomment-1234';
  assert.equal(receiptFor(issueForm, comment, 'https://github.com/example-org/servers').kind, 'form',
    'a comment on the issue that serves as the form is a confirmation');
});

test('a listing page is read only on the destination\'s own site', () => {
  const site = 'https://directory.example.com';
  assert.equal(onSite('https://directory.example.com/tools/pg-bridge', site), true);
  assert.equal(onSite('https://www.directory.example.com/tools/pg-bridge', site), true);
  assert.equal(onSite('https://eu.directory.example.com/tools/pg-bridge', site), true);
  assert.equal(onSite('https://directory.example.com.evil.example/tools', site), false);
  assert.equal(onSite('https://notdirectory.example.com/tools', site), false);
  assert.equal(onSite('http://directory.example.com/tools/pg-bridge', site), false);
  assert.equal(onSite('https://directory.example.com/tools', 'http://directory.example.com'), false);
  assert.equal(onSite('not a url', site), false);
});

test('the agent steps name the branch, the file and the line', () => {
  const steps = agentSteps(base);
  assert.ok(steps.some(step => step.includes('pinler/add-pg-bridge')));
  assert.ok(steps.some(step => step.includes('as line 6')));
  assert.match(steps.at(-1), /record_submission_result/);
  assert.deepEqual(agentSteps({ ...base, method: 'none' }), []);
});

const server = { ...base, destinationId: 'registry:modelcontextprotocol', method: 'registry-api', repository: null, base: null,
  branch: null, file: 'server.json', line: null, before: null, after: null, section: null, pullRequest: null,
  content: '{"name": "io.github.example-org/pg-bridge"}', registry: { api: 'mcp-registry', name: 'io.github.example-org/pg-bridge' } };
const listing = 'https://registry.modelcontextprotocol.io/v0.1/servers/io.github.example-org%2Fpg-bridge/versions/latest';

test('the agent publishes a registry entry with its own login and records the listing', () => {
  const steps = agentSteps(server);
  assert.ok(steps.some(step => step.includes('"mcpName": "io.github.example-org/pg-bridge"')));
  assert.ok(steps.some(step => step.includes('mcp-publisher login github')));
  assert.equal(steps.at(-1), 'Call record_submission_result with ' + listing + '.');
  assert.deepEqual(agentSteps({ ...server, registry: undefined }), []);
  assert.equal(manualLink(server), null);
});

test('a registry receipt names the prepared server on the official registry', () => {
  assert.deepEqual(receiptFor(server, listing), { kind: 'listing', url: listing });
  const older = 'https://registry.modelcontextprotocol.io/v0/servers/io.github.Example-Org%2Fpg-bridge';
  assert.deepEqual(receiptFor(server, older), { kind: 'listing', url: listing });
  assert.equal(sameReceipt(receiptFor(server, listing), receiptFor(server, older)), true);
  assert.equal(typeof receiptFor(server, 'https://registry.modelcontextprotocol.io/v0.1/servers/io.github.example-org%2Fother'), 'string');
  assert.equal(typeof receiptFor(server, 'https://registry.example.com/v0.1/servers/io.github.example-org%2Fpg-bridge'), 'string');
  assert.equal(typeof receiptFor(server, 'https://registry.modelcontextprotocol.io/v0.1/servers/%E0%A4%A'), 'string');
  assert.equal(typeof receiptFor({ ...server, registry: undefined }, listing), 'string');
});
