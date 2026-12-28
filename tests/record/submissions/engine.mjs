// SPDX-License-Identifier: Apache-2.0
// Made-up products and lists for the destinations engine, and the questions asked of it: the prepared change of each of
// the 98 shipped playbooks for twelve shapes of a product, at a time when the rules are fresh and at two later times.
import { createHash } from 'node:crypto';

export const engineFile = 'packages/destinations/dist/index.js';
export const engineSources = ['packages/destinations/src/prepare.ts', 'packages/destinations/src/markdown.ts',
  'packages/destinations/src/render.ts', 'packages/destinations/src/eligibility.ts', 'packages/destinations/src/mcp-registry.ts',
  'packages/destinations/src/catalog.ts'];

// The playbooks were all last read on 2026-12-07: one week later they are fresh, 44 days later the ones read every 30 days
// are stale, 75 days later all are.
export const moments = { fresh: '2026-12-15T09:00:00.000Z', halfStale: '2027-01-20T09:00:00.000Z', stale: '2027-02-20T09:00:00.000Z' };

const healthyFacts = {
  repository: { createdAt: '2024-03-02T10:00:00Z', stars: 640, forks: 41, license: 'MIT', archived: false, releaseCount: 12,
    firstReleaseAt: '2024-05-01T00:00:00Z', pushedAt: '2026-12-10T08:00:00Z' },
  openSource: true,
};

const product = {
  kind: 'mcp-server', name: 'Pg Bridge', summary: 'Reads PostgreSQL for agents, never writes.',
  description: 'A server that answers questions about a PostgreSQL database without changing it.',
  websiteUrl: 'https://pg-bridge.example.com', repositoryUrl: 'https://github.com/example-org/pg-bridge', license: 'MIT',
};

const sentence = 'Keeps a written record of every query it answered, so a reviewer can read them back later on.';

// Twelve shapes of a product. Each names the section asked for, the state of the list file and what the person rewrote.
export const shapes = [
  { shape: 'complete', profile: product, facts: healthyFacts, section: 'Databases', list: 'plain' },
  { shape: 'library with a mixed-case repository', profile: { ...product, kind: 'library', name: 'PgBridge Client',
    repositoryUrl: 'https://github.com/Example-Org/Pg.Bridge', websiteUrl: null, license: 'Apache-2.0' },
  facts: healthyFacts, section: 'developer tools', list: 'windows' },
  { shape: 'service with a website only', profile: { ...product, kind: 'saas', name: 'Notewell', websiteUrl: 'https://www.notewell.example.com/',
    repositoryUrl: null, license: null, summary: 'Shared notes for support teams.' },
  facts: { repository: null, openSource: false }, section: 'Databases', list: 'plain' },
  { shape: 'summary longer than most lists take', profile: { ...product, kind: 'web-app', summary: sentence + ' ' + sentence },
    facts: healthyFacts, section: 'Databases', list: 'plain' },
  { shape: 'summary on two lines', profile: { ...product, kind: 'cli', summary: 'Reads PostgreSQL.\nNever writes to it.' },
    facts: healthyFacts, section: 'Databases', list: 'plain' },
  { shape: 'accented name without a repository', profile: { ...product, kind: 'desktop-app', name: 'Éclair Notes',
    repositoryUrl: null, websiteUrl: 'https://eclair.example.com' }, facts: { repository: null, openSource: null },
  section: 'Databases', list: 'plain' },
  { shape: 'name without Latin letters', profile: { ...product, kind: 'api', name: '数据桥', summary: '只读查询 PostgreSQL。',
    repositoryUrl: null, websiteUrl: 'https://shujuqiao.example.org' }, facts: { repository: null, openSource: true },
  section: 'Databases', list: 'unreadable' },
  { shape: 'quotes and Markdown signs in the words', profile: { ...product, name: 'Pg "Bridge" [beta]',
    summary: 'Reads *rows* | writes nothing; see <docs> & the "notes".', license: 'MIT OR Apache-2.0' },
  facts: healthyFacts, section: 'Databases', list: 'plain' },
  { shape: 'young repository and no section chosen', profile: { ...product, kind: 'ai-agent', name: 'Tidy Agent',
    repositoryUrl: 'https://github.com/example-org/tidy-agent' },
  facts: { repository: { createdAt: '2026-11-25T12:00:00Z', stars: 3, forks: 0, license: null, archived: false, releaseCount: 0,
    firstReleaseAt: null, pushedAt: '2026-11-05T12:00:00Z' }, openSource: false }, section: null, list: 'plain' },
  { shape: 'archived repository and a section the list lacks', profile: { ...product, kind: 'plugin', name: 'Old Hook',
    repositoryUrl: 'https://github.com/example-org/old-hook' },
  facts: { repository: { createdAt: '2019-01-10T00:00:00Z', stars: 900, forks: 120, license: 'Apache-2.0', archived: true,
    releaseCount: 30, firstReleaseAt: '2019-02-01T00:00:00Z', pushedAt: '2024-09-01T00:00:00Z' }, openSource: true },
  section: 'Game Engines', list: 'plain' },
  { shape: 'entry rewritten by the person', profile: product, facts: healthyFacts, section: 'Databases', list: 'plain', rewritten: true },
  { shape: 'already listed everywhere', profile: product, facts: healthyFacts, section: 'Databases', list: 'listed', listed: true },
];

const knownEntries = {
  Databases: [
    '- [Alpha Store](https://github.com/example-alpha/alpha-store) - Keeps rows in order.',
    '- [Quartz Index](https://quartz.example.net) - Searches logs.',
    '  - [Quartz plugin](https://github.com/example-quartz/plugin) - Nested under Quartz.',
    '- [Zeta Cache](https://github.com/example-zeta/zeta-cache) - Caches answers.',
  ],
  tools: ['* [Beacon CLI](https://github.com/example-beacon/beacon) - Runs checks.', '* [Mortar](https://mortar.example.org) - Builds images.'],
};

// The list file of a Markdown list as a destination might keep it: a table of contents, two sections, a code block.
export function listFile(name, variant) {
  const tools = [...knownEntries.tools];
  if (variant === 'listed') tools.push('* [Pg Bridge](https://github.com/example-org/pg-bridge) - Already here.');
  const lines = ['# ' + name, '', 'A list kept by its readers. Read the contribution guide first.', '', '## Contents', '',
    '- [Databases](#databases)', '- [Developer Tools](#developer-tools)', '', '## Databases', '', ...knownEntries.Databases, '',
    '```sh', '- [Not an entry](https://github.com/example-code/inside) - Inside a code block.', '```', '', '## Developer Tools', '',
    ...tools, ''];
  return lines.join(variant === 'windows' ? '\r\n' : '\n');
}

const shortHash = (text) => createHash('sha1').update(text).digest('hex');

// What the server would have read for this playbook: the list file, the head of the repository, or nothing.
function targetFile(playbook, variant, index) {
  const target = playbook.target;
  if (!target || variant === 'unreadable') return null;
  const branch = index % 3 === 0 ? 'master' : 'main';
  const sha = shortHash(playbook.id + ' ' + variant);
  if (target.layout === 'file-per-entry') return { branch, sha, content: '' };
  return { branch, sha, content: listFile(playbook.name, variant) };
}

function rewrittenEntry(playbook, engine, profile) {
  const ownWords = 'Answers SQL questions over read replicas, for agents.';
  if (!engine.takesListLine(playbook)) return ownWords;
  return '[' + profile.name + '](' + profile.repositoryUrl + ') - ' + ownWords;
}

// One question to `prepareSubmission`, with the playbook named by its id in the shipped catalogue.
export function prepareInput(playbook, shape, now, index, engine) {
  const listed = Boolean(shape.listed);
  return {
    playbook: playbook.id, profile: shape.profile, facts: shape.facts, section: shape.section,
    file: targetFile(playbook, shape.list, index), pathExists: listed, listedInSearch: listed && Boolean(playbook.search),
    entry: shape.rewritten ? rewrittenEntry(playbook, engine, shape.profile) : null, now,
  };
}

export function prepareRunner(engine, catalog) {
  const byId = new Map(catalog.map((playbook) => [playbook.id, playbook]));
  return (input) => {
    const playbook = byId.get(input.playbook);
    if (!playbook) throw new Error('No shipped playbook has the id ' + input.playbook);
    return engine.prepareSubmission({ ...input, playbook, now: new Date(input.now) });
  };
}

export function prepareCases(catalog, engine) {
  const cases = [];
  catalog.forEach((playbook, index) => {
    for (const shape of shapes) {
      cases.push({ note: playbook.id + ', ' + shape.shape, input: [prepareInput(playbook, shape, moments.fresh, index, engine)] });
    }
    for (const moment of [moments.halfStale, moments.stale]) {
      cases.push({ note: playbook.id + ', complete, at ' + moment, input: [prepareInput(playbook, shapes[0], moment, index, engine)] });
    }
  });
  return cases;
}
