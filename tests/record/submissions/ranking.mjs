// SPDX-License-Identifier: Apache-2.0
// Made-up projects for the ranking of destinations: what the product is, which entries it already has, how often its AI
// answers cited each site and what was read about each site. The shipped catalogue gets a few made-up playbooks on top,
// for what no shipped one says yet: a review time, a list that merged nothing, and a chain of requirements.

export const destinationsFile = 'apps/api/dist/destinations.service.js';

const facts = { createdAt: '2025-06-01T00:00:00Z', stars: 240, forks: 12, license: 'MIT', archived: false, releaseCount: 6,
  firstReleaseAt: '2025-07-01T00:00:00Z', pushedAt: '2026-12-10T08:00:00Z' };

const profile = (changes) => ({ projectId: 'project-1', name: 'Pg Bridge', kind: 'mcp-server', summary: 'Reads PostgreSQL databases for AI agents.',
  description: 'A server.', websiteUrl: 'https://pg-bridge.example.com', repositoryUrl: 'https://github.com/example-org/pg-bridge',
  license: 'MIT', pricing: 'free', openSource: true, categories: ['databases', 'developer tools'], facts, revision: 3, ...changes });

export const profiles = [
  ['a server for databases', profile({})],
  ['a library with no facts read yet', profile({ kind: 'library', categories: ['testing'], summary: 'Small helpers for tests.', facts: null, openSource: null })],
  ['a closed hosted service', profile({ kind: 'saas', categories: ['analytics', 'marketing'], summary: 'Dashboards for small shops.',
    repositoryUrl: null, openSource: false, facts: null, license: null })],
  ['a young command line tool', profile({ kind: 'cli', categories: ['ai', 'productivity'], summary: 'An AI helper in the terminal.',
    facts: { ...facts, createdAt: '2026-12-01T00:00:00Z', stars: 1, releaseCount: 0, firstReleaseAt: null } })],
  ['an agent with words of two letters', profile({ kind: 'ai-agent', categories: ['AI', 'ML', 'go'], summary: 'An AI agent, in Go.' })],
  ['a dataset, which one list takes', profile({ kind: 'dataset', categories: ['data'] })],
  ['a kind no destination takes', profile({ kind: 'other', categories: [] })],
  ['a server whose words carry accents', profile({ categories: ['bases de données', 'Développeurs'], summary: 'Lit vos données PostgreSQL pour les agents IA.' }), 'once'],
];

const extra = (id, changes) => ({ schemaVersion: 1, id, revision: 1, kind: 'directory', name: changes.name,
  url: 'https://' + id.split(':')[1] + '.example.com', topics: ['databases', 'mcp'], accepts: ['mcp-server', 'cli'],
  method: 'web-form', automation: 'prepared', form: { url: 'https://' + id.split(':')[1] + '.example.com/submit' },
  policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07', ...changes });

export const extraPlaybooks = [
  extra('directory:same-day-review', { name: 'Same Day Review', review: { days: 0, source: 'https://same-day-review.example.com/rules', readAt: '2026-12-08' } }),
  extra('directory:next-day-review', { name: 'Next Day Review', review: { days: 1, source: 'https://next-day-review.example.com/rules', readAt: '2026-12-08' } }),
  extra('directory:slow-review', { name: 'Slow Review', review: { days: 14, source: 'https://slow-review.example.com/rules', readAt: '2026-12-09' },
    staleAfterDays: 30 }),
  { schemaVersion: 1, id: 'github:example-org/quiet-list', revision: 1, kind: 'curated-list', name: 'Quiet List',
    url: 'https://github.com/example-org/quiet-list', topics: ['databases'], accepts: ['mcp-server', 'library'],
    method: 'github-pull-request', automation: 'automatic',
    target: { layout: 'markdown-list', repository: 'example-org/quiet-list', file: 'README.md', sections: 'by-heading', ordering: 'alphabetical' },
    entry: { template: '[{{name}}]({{url}}) - {{summary}}', summaryMaxLength: 100 }, pullRequest: { title: 'Add {{name}}' },
    throughput: { mergedPullRequests90d: 0, openPullRequests: 9, measuredAt: '2026-12-01' },
    policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07' },
  extra('directory:needs-two', { name: 'Needs Two', requires: [{ destination: 'directory:same-day-review', state: 'accepted' },
    { destination: 'directory:not-in-catalogue', state: 'sent' }] }),
  extra('directory:strict-rules', { name: 'Strict Rules', eligibility: [{ fact: 'repository.stars', min: 1000, reason: 'Needs a thousand stars.' },
    { fact: 'repository.license', present: true, reason: 'Needs a licence.' }] }),
];

const row = (destinationId, state, id) => ({ destinationId, state, id });

// What a project already has, the citations of its answers and the readings of sites. Each is asked for every profile.
export const situations = [
  { name: 'a new project', open: [], cited: {}, measured: {} },
  { name: 'entries under way and sites cited', open: [row('directory:glama', 'listed', 'entry-1'), row('registry:modelcontextprotocol', 'sent', 'entry-2'),
    row('directory:same-day-review', 'approved', 'entry-3'), row('directory:mcpservers-org', 'needs_you', 'entry-4')],
  cited: { 'glama.ai': 1, 'mcp.directory': 2, 'pulsemcp.com': 7, 'smithery.ai': 1000, 'github.com': 40, 'same-day-review.example.com': 3 },
  measured: { 'glama.ai': { referringDomains: { value: 900, readAt: '2026-12-10', runId: 'run-1' }, monthlyVisits: null },
    'mcp.directory': { referringDomains: { value: 900, readAt: '2026-12-11', runId: 'run-2' }, monthlyVisits: { value: 5000, readAt: '2026-12-11', runId: 'run-3' } },
    'pulsemcp.com': { referringDomains: null, monthlyVisits: { value: 120000, readAt: '2026-12-09', runId: 'run-4' } },
    'smithery.ai': { referringDomains: { value: 0, readAt: '2026-12-09', runId: 'run-5' }, monthlyVisits: { value: 0, readAt: '2026-12-09', runId: 'run-6' } } } },
  { name: 'requirements met', open: [row('directory:same-day-review', 'accepted', 'entry-5'), row('directory:not-in-catalogue', 'listed', 'entry-6'),
    row('registry:modelcontextprotocol', 'listed', 'entry-7'), row('directory:glama', 'sent', 'entry-8')], cited: {}, measured: {} },
];

export const goals = ['fit', 'authority', 'reach'];
export const rankingMoments = ['2026-12-15T09:00:00.000Z', '2027-01-10T09:00:00.000Z', '2027-02-20T09:00:00.000Z'];

// Rows of all entries of a project, for the choice of replacements.
export const replacementCases = [
  { note: 'a declined list is replaced by lists first', id: 'entry-9', rows: [row('github:punkpeye/awesome-mcp-servers', 'declined', 'entry-9'),
    row('directory:glama', 'listed', 'entry-1')] },
  { note: 'a removed directory is replaced by directories first', id: 'entry-10', rows: [row('directory:mcp-directory', 'removed', 'entry-10')] },
  { note: 'a removed entry of a destination no longer shipped', id: 'entry-11', rows: [row('directory:gone', 'removed', 'entry-11')] },
  { note: 'a listed entry has no replacements', id: 'entry-1', rows: [row('directory:glama', 'listed', 'entry-1')] },
  { note: 'a withdrawn entry has no replacements', id: 'entry-12', rows: [row('directory:glama', 'withdrawn', 'entry-12')] },
  { note: 'an entry of another project', id: 'entry-99', rows: [row('directory:glama', 'listed', 'entry-1')] },
];

export const candidateCases = [
  { note: 'sites no playbook covers, most cited first', domain: 'pg-bridge.example.com', website: 'https://www.pg-bridge.example.com/docs',
    cited: { 'blog.example.org': 4, 'news.example.net': 4, 'reviews.example.com': 9, 'github.com': 50, 'glama.ai': 8, 'docs.pg-bridge.example.com': 30,
      'pg-bridge.example.com': 12, 'notpg-bridge.example.com': 1 }, page: { offset: 0, limit: 10 } },
  { note: 'the project domain with www and another website', domain: 'www.Example-Shop.test', website: 'https://shop-two.example.com',
    cited: { 'example-shop.test': 3, 'a.example-shop.test': 2, 'shop-two.example.com': 5, 'x.shop-two.example.com': 1, 'other.example.com': 1 },
    page: { offset: 0, limit: 10 } },
  { note: 'no profile yet', domain: 'pg-bridge.example.com', profile: false, cited: { 'other.example.com': 2, 'pg-bridge.example.com': 1 },
    page: { offset: 0, limit: 10 } },
  { note: 'the second page, a profile without a website', domain: 'pg-bridge.example.com', website: null, cited: { 'a.example.com': 1, 'b.example.com': 2, 'c.example.com': 3,
    'd.example.com': 2 }, page: { offset: 1, limit: 2 } },
];

export const candidateProfile = profiles[0][1];

const event = (submissionId, destinationId, linkedLists) => ({ submissionId, destinationId, detail: linkedLists === undefined ? {} : { linkedLists } });
export const linkedListCases = [
  { note: 'lists linked from two prepared lists, the newest preparation of each entry only', repositoryUrl: 'https://github.com/example-org/pg-bridge',
    rows: [event('entry-1', 'github:punkpeye/awesome-mcp-servers', ['example-org/linked-one', 'Example-Org/Linked-Two', 'punkpeye/awesome-mcp-servers']),
      event('entry-1', 'github:punkpeye/awesome-mcp-servers', ['example-org/older-only']),
      event('entry-2', 'github:appcypher/awesome-mcp-servers', ['example-org/linked-two', 'example-org/pg-bridge', 'example-org/linked-three']),
      event('entry-3', 'directory:gone', ['example-org/from-gone']), event('entry-4', 'github:wong2/awesome-mcp-servers', null),
      event('entry-5', 'github:wong2/awesome-mcp-servers', ['example-org/linked-one', 'example-org/linked-one'])], page: { offset: 0, limit: 10 } },
  { note: 'no profile, a page of one', profile: false, rows: [event('entry-1', 'github:punkpeye/awesome-mcp-servers', ['b/two', 'a/one'])],
    page: { offset: 1, limit: 1 } },
];

export const searches = [[{ offset: 0, limit: 5 }, undefined, undefined], [{ offset: 0, limit: 100 }, 'mcp', 'directory'],
  [{ offset: 2, limit: 3 }, '  MCP  ', undefined], [{ offset: 0, limit: 100 }, 'github:punkpeye', undefined],
  [{ offset: 0, limit: 100 }, 'x'.repeat(120), undefined], [{ offset: 0, limit: 100 }, 'x'.repeat(121), undefined],
  [{ offset: 0, limit: 100 }, 'x'.repeat(121), 'robot'], [{ offset: 0, limit: 100 }, undefined, 'registry'],
  [{ offset: 0, limit: 100 }, '', 'launch-platform'], [{ offset: 0, limit: 100 }, 'données', undefined],
  [{ offset: 0, limit: 100 }, 'é'.repeat(120), undefined], [{ offset: 0, limit: 100 }, 'é'.repeat(121), undefined],
  [{ offset: 0, limit: 100 }, 'Awesome', 'curated-list'], [{ offset: 0, limit: 100 }, 'AWESOME', 'registry']];
