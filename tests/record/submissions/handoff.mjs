// SPDX-License-Identifier: Apache-2.0
// Made-up questions about what happens once an entry is approved: the steps an agent follows, the link a person sends it
// from by hand, which recorded address stands for which receipt, and where a pull request or an issue stands on GitHub.

export const handoffFile = 'apps/api/dist/submission-handoff.js';
export const trackingFile = 'apps/api/dist/submission-tracking.js';
export const registryFile = 'packages/destinations/dist/mcp-registry.js';

const registryOrigin = 'https://registry.modelcontextprotocol.io';

// Addresses a person or an agent might record for a change, right and wrong, by the way the change is sent.
export function addressesFor(change, site) {
  const repository = change.repository ?? change.issue?.repository ?? 'example-org/list';
  const upper = repository.toUpperCase();
  const github = 'https://github.com/';
  const common = ['', 'not an address', 'ftp://example.com/x', github + 'example-org/elsewhere/pull/3'];
  if (change.method === 'github-pull-request') {
    return [...common, github + repository + '/pull/12', github + repository + '/pull/12/', github + upper + '/pull/12',
      'http://github.com/' + repository + '/pull/12', 'https://www.github.com/' + repository + '/pull/12', github + repository + '/pull/12/files',
      github + repository + '/pull/12?diff=split', github + repository + '/pull/12#discussion', github + repository + '/issues/12',
      github + repository + '/pull/0012', github + repository + '/pull/abc', github + repository + '/pulls/12'];
  }
  if (change.method === 'github-issue') {
    return [...common, github + repository + '/issues/7', github + repository + '/issues/7/', github + upper + '/issues/7',
      github + repository + '/issues/7#issuecomment-1', github + repository + '/pull/7', github + repository + '/issues/new'];
  }
  if (change.method === 'web-form') {
    const host = new URL(site).hostname.replace(/^www\./, '');
    const form = change.form?.url ?? 'https://' + host + '/submit';
    return [...common, 'https://' + host + '/tools/pg-bridge', 'https://www.' + host + '/tools/pg-bridge', 'https://app.' + host + '/p/pg-bridge',
      'http://' + host + '/tools/pg-bridge', form, form + '/', form + '?sent=1', form + '#thanks', 'https://mail.example.org/thanks',
      'https://not' + host + '/tools/pg-bridge', 'https://' + host.toUpperCase() + '/Tools/Pg-Bridge'];
  }
  if (change.method === 'registry-api') {
    const name = change.registry?.name ?? 'io.github.example-org/pg-bridge';
    const encoded = encodeURIComponent(name);
    return [...common, registryOrigin + '/v0.1/servers/' + encoded + '/versions/latest', registryOrigin + '/v0/servers/' + encoded,
      registryOrigin + '/v0.1/servers/' + name + '/versions/1.2.0', registryOrigin + '/v0/servers/' + encoded.toUpperCase(),
      registryOrigin + '/servers/' + name, 'https://registry.example.com/v0/servers/' + encoded, registryOrigin + '/v0/servers/io.github.other/x',
      registryOrigin + '/v0/servers/' + encoded + 'x'];
  }
  return [...common, 'https://directory.example.com/listing'];
}

// Pairs of receipts that might stand for the same thing.
export function receiptPairs(receipts) {
  const pairs = [];
  for (const first of receipts) {
    for (const second of receipts) pairs.push([first, second]);
  }
  return pairs;
}

const review = (login, state, submittedAt) => ({ login, state, submittedAt });
const comment = (login, createdAt, bot = false) => ({ login, bot, createdAt, url: 'https://github.com/example-org/list/pull/7#issuecomment-' + createdAt.slice(8, 10) + createdAt.slice(11, 13) });
const thread = (changes = {}) => ({ url: 'https://github.com/example-org/list/pull/7', open: true, merged: false, stateReason: null,
  author: 'maker', reviews: [], comments: [], ...changes });

export const threads = [
  ['open and quiet', thread()], ['merged', thread({ open: false, merged: true })], ['closed without merging', thread({ open: false })],
  ['merged but still open', thread({ merged: true })], ['issue completed', thread({ open: false, stateReason: 'completed' })],
  ['issue not planned', thread({ open: false, stateReason: 'not_planned' })], ['issue reopened', thread({ stateReason: 'reopened' })],
  ['changes requested', thread({ reviews: [review('keeper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z')] })],
  ['changes requested then approved', thread({ reviews: [review('keeper', 'APPROVED', '2026-12-02T10:00:00Z'),
    review('keeper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z')] })],
  ['approved then a comment review', thread({ reviews: [review('keeper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z'),
    review('keeper', 'COMMENTED', '2026-12-03T10:00:00Z')] })],
  ['changes requested then dismissed', thread({ reviews: [review('keeper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z'),
    review('keeper', 'DISMISSED', '2026-12-02T10:00:00Z')] })],
  ['two reviewers, one still asks', thread({ reviews: [review('keeper', 'APPROVED', '2026-12-02T10:00:00Z'),
    review('helper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z')] })],
  ['the same reviewer in other letter case', thread({ reviews: [review('Keeper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z'),
    review('keeper', 'APPROVED', '2026-12-02T10:00:00Z')] })],
  ['two reviews at the same second', thread({ reviews: [review('keeper', 'APPROVED', '2026-12-01T10:00:00Z'),
    review('keeper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z')] })],
  ['pending review', thread({ reviews: [review('keeper', 'PENDING', '2026-12-01T10:00:00Z')] })],
  ['a question from a keeper', thread({ comments: [comment('maker', '2026-12-01T09:00:00Z'), comment('Keeper', '2026-12-01T11:00:00Z')] })],
  ['the author answered last', thread({ comments: [comment('keeper', '2026-12-01T11:00:00Z'), comment('MAKER', '2026-12-01T12:00:00Z')] })],
  ['a bot spoke last', thread({ comments: [comment('maker', '2026-12-01T09:00:00Z'), comment('lint-bot[bot]', '2026-12-01T13:00:00Z', true)] })],
  ['a bot spoke after a keeper', thread({ comments: [comment('keeper', '2026-12-01T09:00:00Z'), comment('lint-bot[bot]', '2026-12-01T13:00:00Z', true)] })],
  ['comments out of order', thread({ comments: [comment('keeper', '2026-12-02T09:00:00Z'), comment('maker', '2026-12-01T09:00:00Z')] })],
  ['changes requested and a later author comment', thread({ reviews: [review('keeper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z')],
    comments: [comment('maker', '2026-12-02T09:00:00Z')] })],
  ['closed with a waiting question', thread({ open: false, comments: [comment('keeper', '2026-12-01T09:00:00Z')] })],
  ['merged with changes requested', thread({ open: false, merged: true, reviews: [review('keeper', 'CHANGES_REQUESTED', '2026-12-01T10:00:00Z')] })],
  ['two comments at the same second', thread({ comments: [comment('maker', '2026-12-01T09:00:00Z'), comment('keeper', '2026-12-01T09:00:00Z')] })],
];

const logins = ['maker', 'Maker', 'keeper', 'helper', 'lint-bot[bot]'];
const states = ['APPROVED', 'CHANGES_REQUESTED', 'COMMENTED', 'DISMISSED', 'PENDING'];

// Threads drawn from a seed, so every mix of reviews, comments and ends is asked a few times.
export function seededThreads(seeded, count) {
  const random = seeded(29);
  const time = () => '2026-12-0' + (1 + random.below(3)) + 'T1' + random.below(4) + ':00:00Z';
  return Array.from({ length: count }, () => {
    const reviews = Array.from({ length: random.below(4) }, () => review(random.pick(logins), random.pick(states), time()));
    const comments = Array.from({ length: random.below(4) }, () => {
      const login = random.pick(logins);
      return comment(login, time(), login.endsWith('[bot]'));
    });
    const open = random.below(3) > 0;
    return thread({ open, merged: !open && random.below(2) === 1, stateReason: random.pick([null, 'completed', 'not_planned', 'reopened']),
      reviews, comments });
  });
}

export const registryProfiles = [
  { name: 'Pg Bridge', summary: 'Reads PostgreSQL for agents.', description: 'A server.', websiteUrl: 'https://pg-bridge.example.com',
    repositoryUrl: 'https://github.com/example-org/pg-bridge', license: 'MIT' },
  { name: 'Pg Bridge', summary: 'Reads PostgreSQL for agents.', description: 'A server.', websiteUrl: null,
    repositoryUrl: 'https://github.com/Example-Org/Pg.Bridge.git', license: null },
  { name: 'Pg Bridge', summary: 'x'.repeat(100), description: 'A server.', websiteUrl: null,
    repositoryUrl: 'https://www.github.com/example-org/pg-bridge/', license: null },
  { name: 'Pg Bridge', summary: 'x'.repeat(101), description: 'A server.', websiteUrl: null, repositoryUrl: null, license: null },
  { name: 'Pg Bridge', summary: 'Reads "PostgreSQL" \\ for <agents> & 数据.', description: 'A server.', websiteUrl: 'https://pg-bridge.example.com/docs?x=1',
    repositoryUrl: 'https://github.com/example-org/pg-bridge', license: null },
  { name: 'Pg Bridge', summary: 'Two\nlines.', description: 'A server.', websiteUrl: null, repositoryUrl: 'https://gitlab.com/example-org/pg-bridge', license: null },
];
export const registryEntries = [null, 'Own words for the registry.', 'y'.repeat(101), 'Line\r\nbreak.', ''];
