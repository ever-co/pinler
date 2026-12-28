// SPDX-License-Identifier: Apache-2.0
// Made-up entries that were sent, and what the destination shows when they are checked again: a thread on GitHub, a
// listing page on the destination's site, or the registry's record. Also the summaries a writing model proposes.

export const submissionsFile = 'apps/api/dist/submissions.service.js';
export const registryReaderFile = 'apps/api/dist/registry-reader.js';

export const checkProfile = { projectId: 'project-1', name: 'Pg Bridge', kind: 'mcp-server', summary: 'Reads PostgreSQL databases for AI agents.',
  description: 'A server that answers questions about a PostgreSQL database.', websiteUrl: 'https://pg-bridge.example.com',
  repositoryUrl: 'https://github.com/example-org/pg-bridge', license: 'MIT', pricing: 'free', openSource: true,
  categories: ['databases', 'developer tools'], facts: null, revision: 3 };

const prRepository = 'punkpeye/awesome-mcp-servers';
const pr = { kind: 'pull-request', url: 'https://github.com/' + prRepository + '/pull/12', number: 12 };
const issue = { kind: 'issue', url: 'https://github.com/example-org/list/issues/7', number: 7 };
const page = { kind: 'listing', url: 'https://glama.ai/mcp/servers/pg-bridge' };
const registryReceipt = { kind: 'listing', url: 'https://registry.modelcontextprotocol.io/v0.1/servers/io.github.example-org%2Fpg-bridge/versions/latest' };

// A sent entry. `change` holds only what checking reads.
export function sentRow(changes) {
  return { id: 'entry-1', projectId: 'project-1', destinationId: 'github:punkpeye/awesome-mcp-servers', destinationRevision: 1, profileRevision: 3,
    state: 'sent', route: 'manual', section: 'Databases', entryOverride: null,
    change: { method: 'github-pull-request', repository: prRepository, file: 'README.md' }, contentHash: 'hash-1', problems: [],
    sections: ['Databases'], requestKey: 'request-1', approvedHash: 'hash-1', approvedAt: '2026-12-10T09:00:00.000Z', receipt: pr,
    error: null, lastCheckedAt: '2026-12-14T09:00:00.000Z', createdAt: '2026-12-09T09:00:00.000Z', updatedAt: '2026-12-10T09:00:00.000Z',
    ...changes };
}

const review = (login, state, submittedAt) => ({ login, state, submittedAt });
const thread = (changes) => ({ url: pr.url, open: true, merged: false, stateReason: null, author: 'maker', reviews: [], comments: [], ...changes });
const asked = { login: 'keeper', bot: false, createdAt: '2026-12-13T10:00:00Z', url: pr.url + '#issuecomment-5' };

export const threadChecks = [
  { note: 'still open', row: sentRow({}), thread: thread({}) },
  { note: 'merged', row: sentRow({}), thread: thread({ open: false, merged: true }) },
  { note: 'closed without merging', row: sentRow({}), thread: thread({ open: false }) },
  { note: 'gone from GitHub', row: sentRow({}), thread: null },
  { note: 'a keeper asks a question', row: sentRow({}), thread: thread({ comments: [asked] }) },
  { note: 'the same question again is no news', row: sentRow({ state: 'needs_you' }), thread: thread({ comments: [asked] }),
    lastEvent: { detail: { from: 'sent', reason: 'comment', url: asked.url } } },
  { note: 'a new question moves the link', row: sentRow({ state: 'needs_you' }), thread: thread({ comments: [asked, { ...asked, createdAt: '2026-12-14T08:00:00Z', url: pr.url + '#issuecomment-9' }] }),
    lastEvent: { detail: { from: 'sent', reason: 'comment', url: asked.url } } },
  { note: 'changes requested after a question', row: sentRow({ state: 'needs_you' }),
    thread: thread({ url: pr.url + '#pullrequestreview-3', reviews: [review('keeper', 'CHANGES_REQUESTED', '2026-12-13T11:00:00Z')] }),
    lastEvent: { detail: { from: 'sent', reason: 'comment', url: asked.url } } },
  { note: 'no earlier check was kept', row: sentRow({ state: 'needs_you' }), thread: thread({ comments: [asked] }), lastEvent: null },
  { note: 'answered, back to waiting', row: sentRow({ state: 'needs_you' }), thread: thread({ comments: [asked, { ...asked, login: 'maker', createdAt: '2026-12-14T08:00:00Z' }] }) },
  { note: 'an issue completed', row: sentRow({ change: { method: 'github-issue', issue: { repository: 'example-org/list' } }, receipt: issue }),
    thread: thread({ url: issue.url, open: false, stateReason: 'completed' }) },
  { note: 'an issue closed as not planned', row: sentRow({ change: { method: 'github-issue', issue: { repository: 'example-org/list' } }, receipt: issue }),
    thread: thread({ url: issue.url, open: false, stateReason: 'not_planned' }) },
  { note: 'an issue gone from GitHub', row: sentRow({ change: { method: 'github-issue', issue: { repository: 'example-org/list' } }, receipt: issue }), thread: null },
  { note: 'an issue without its repository', row: sentRow({ change: { method: 'github-issue' }, receipt: issue }), thread: thread({}) },
  { note: 'a pull request without its repository', row: sentRow({ change: { method: 'github-pull-request' } }), thread: thread({}) },
  { note: 'a receipt without a number', row: sentRow({ receipt: { kind: 'pull-request', url: pr.url } }), thread: thread({}) },
  { note: 'a receipt of a form', row: sentRow({ receipt: { kind: 'form', url: 'https://directory.example.com/thanks' } }), thread: thread({}) },
  { note: 'no receipt', row: sentRow({ receipt: null }), thread: thread({}) },
  { note: 'an entry still waiting to be approved', row: sentRow({ state: 'approved' }), thread: thread({}) },
  { note: 'an accepted entry is not followed', row: sentRow({ state: 'accepted' }), thread: thread({ open: false, merged: true }) },
  { note: 'the entry moved meanwhile', row: sentRow({}), thread: thread({ open: false, merged: true }), lost: true },
  { note: 'two refusals: not sent yet and no receipt', row: sentRow({ state: 'approved', receipt: null }), thread: thread({}) },
  { note: 'two refusals: no number and no repository', row: sentRow({ change: { method: 'github-pull-request' }, receipt: { kind: 'pull-request', url: pr.url } }), thread: thread({}) },
];

const glama = (changes) => sentRow({ destinationId: 'directory:glama', change: { method: 'web-form', form: { url: 'https://glama.ai/mcp/servers/submit' } },
  receipt: page, ...changes });
const link = (href, rel = []) => ({ href, rel });
const shown = (changes) => ({ state: 'found', mentions: true, link: link('https://github.com/example-org/pg-bridge', ['nofollow']), indexable: true, ...changes });

export const pageChecks = [
  { note: 'the page lists the product', row: glama({}), page: shown({}) },
  { note: 'the page lists the product without a link', row: glama({}), page: shown({ link: null, indexable: false }) },
  { note: 'the page does not exist yet', row: glama({}), page: { state: 'missing' } },
  { note: 'the page cannot be read', row: glama({}), page: { state: 'unreadable' } },
  { note: 'the page does not mention the product', row: glama({}), page: { state: 'found', mentions: false } },
  { note: 'a listed entry whose page went away', row: glama({ state: 'listed' }), page: { state: 'missing' } },
  { note: 'a listed entry whose page cannot be read', row: glama({ state: 'listed' }), page: { state: 'unreadable' } },
  { note: 'a listed entry, the same reading as before', row: glama({ state: 'listed' }), page: shown({}),
    lastEvent: { detail: { url: page.url, link: { rel: ['nofollow'], href: 'https://github.com/example-org/pg-bridge' }, indexable: true } } },
  { note: 'a listed entry, the link lost its nofollow', row: glama({ state: 'listed' }), page: shown({ link: link('https://github.com/example-org/pg-bridge') }),
    lastEvent: { detail: { url: page.url, link: { rel: ['nofollow'], href: 'https://github.com/example-org/pg-bridge' }, indexable: true } } },
  { note: 'a listed entry, the page may no longer be indexed', row: glama({ state: 'listed' }), page: shown({ indexable: false }),
    lastEvent: { detail: { url: page.url, link: { rel: ['nofollow'], href: 'https://github.com/example-org/pg-bridge' }, indexable: true } } },
  { note: 'a listed entry, the link went away', row: glama({ state: 'listed' }), page: shown({ link: null }),
    lastEvent: { detail: { url: page.url, link: { rel: ['nofollow'], href: 'https://github.com/example-org/pg-bridge' }, indexable: true } } },
  { note: 'a listed entry checked before links were kept', row: glama({ state: 'listed' }), page: shown({}), lastEvent: { detail: { url: page.url } } },
  { note: 'a listed entry never checked before', row: glama({ state: 'listed' }), page: shown({}), lastEvent: null },
  { note: 'a listed entry, the reader gave no link facts', row: glama({ state: 'listed' }), page: { state: 'found', mentions: true } },
  { note: 'a destination no longer shipped', row: glama({ destinationId: 'directory:gone' }), page: shown({}) },
  { note: 'a listing without an address', row: glama({ receipt: { kind: 'listing' } }), page: shown({}) },
  { note: 'a removed entry is not followed', row: glama({ state: 'removed' }), page: shown({}) },
  { note: 'two refusals: no address on a destination no longer shipped', row: glama({ destinationId: 'directory:gone', receipt: { kind: 'listing' } }), page: shown({}) },
];

const registryRow = (changes) => sentRow({ destinationId: 'registry:modelcontextprotocol',
  change: { method: 'registry-api', registry: { name: 'io.github.example-org/pg-bridge' } }, receipt: registryReceipt, ...changes });
const registryAddress = 'https://registry.modelcontextprotocol.io/v0.1/servers/io.github.example-org%2Fpg-bridge/versions/latest';
const meta = (status) => JSON.stringify({ server: { name: 'io.github.example-org/pg-bridge' },
  _meta: { 'io.modelcontextprotocol.registry/official': { status } } });

export const registryChecks = [
  { note: 'active', row: registryRow({}), pages: { [registryAddress]: { body: meta('active') } } },
  { note: 'deprecated still counts as listed', row: registryRow({}), pages: { [registryAddress]: { body: meta('deprecated') } } },
  { note: 'an unknown status counts as active', row: registryRow({}), pages: { [registryAddress]: { body: meta('paused') } } },
  { note: 'no status at all', row: registryRow({}), pages: { [registryAddress]: { body: '{}' } } },
  { note: 'deleted before it was listed', row: registryRow({}), pages: { [registryAddress]: { body: meta('deleted') } } },
  { note: 'not there yet', row: registryRow({}), pages: { [registryAddress]: { status: 404 } } },
  { note: 'listed, then deleted', row: registryRow({ state: 'listed' }), pages: { [registryAddress]: { body: meta('deleted') } } },
  { note: 'listed, then gone', row: registryRow({ state: 'listed' }), pages: { [registryAddress]: { status: 404 } } },
  { note: 'listed and still active', row: registryRow({ state: 'listed' }), pages: { [registryAddress]: { body: meta('active') } } },
  { note: 'the registry fails', row: registryRow({}), pages: { [registryAddress]: { status: 502 } } },
  { note: 'the registry cannot be reached', row: registryRow({}), pages: {} },
  { note: 'the registry answers something that is not JSON', row: registryRow({}), pages: { [registryAddress]: { body: '<html>' } } },
  { note: 'the registry answers null', row: registryRow({}), pages: { [registryAddress]: { body: 'null' } } },
  { note: 'another registry address, its last slashes dropped', row: registryRow({}), registryUrl: 'https://registry.example.test///',
    pages: { 'https://registry.example.test/v0.1/servers/io.github.example-org%2Fpg-bridge/versions/latest': { body: meta('active') } } },
];

// What a writing model answers when it is asked for a summary, by destination.
const reply = (text, changes) => ({ reply: { text, model: 'writer-model-1', inputTokens: 410, outputTokens: 22, ...changes } });
export const summaryChecks = [
  { note: 'a list with a limit of its own', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: reply('{"summary":"Answers questions about a PostgreSQL database."}') },
  { note: 'line breaks become spaces', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: reply('{"summary":"  Answers questions \\r\\n\\n about a\\ndatabase.  "}') },
  { note: 'empty', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: reply('{"summary":"   "}') },
  { note: 'not a text', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: reply('{"summary":42}') },
  { note: 'not JSON', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: reply('Here is a summary: Answers questions.') },
  { note: 'JSON null', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: reply('null') },
  { note: 'a form without a limit takes the profile limit', destinationId: 'directory:glama', answers: reply('{"summary":"' + 'x'.repeat(500) + '"}', { model: undefined, inputTokens: undefined }) },
  { note: 'one character over the profile limit', destinationId: 'directory:glama', answers: reply('{"summary":"' + 'x'.repeat(501) + '"}') },
  { note: 'the registry', destinationId: 'registry:modelcontextprotocol', answers: reply('{"summary":"Reads PostgreSQL for agents."}') },
  { note: 'the registry, at its limit', destinationId: 'registry:modelcontextprotocol', answers: reply('{"summary":"' + 'y'.repeat(100) + '"}') },
  { note: 'the registry, one over its limit', destinationId: 'registry:modelcontextprotocol', answers: reply('{"summary":"' + 'y'.repeat(101) + '"}') },
  { note: 'the registry, at its limit in letters of two bytes', destinationId: 'registry:modelcontextprotocol', answers: reply('{"summary":"' + 'é'.repeat(100) + '"}') },
  { note: 'the registry, one over in letters of two bytes', destinationId: 'registry:modelcontextprotocol', answers: reply('{"summary":"' + 'é'.repeat(101) + '"}') },
  { note: 'the registry, 50 signs of four bytes count as 100', destinationId: 'registry:modelcontextprotocol', answers: reply('{"summary":"' + '😀'.repeat(50) + '"}') },
  { note: 'the registry, 51 signs of four bytes count as 102', destinationId: 'registry:modelcontextprotocol', answers: reply('{"summary":"' + '😀'.repeat(51) + '"}') },
  { note: 'a number written as 1e3', destinationId: 'directory:glama', answers: reply('{"summary":1e3}') },
  { note: 'the same member twice, the last one counts', destinationId: 'directory:glama', answers: reply('{"summary":"First.","summary":"Second."}') },
  { note: 'the model fails with its own sentence', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: { writerError: 'The writing account ran out of credit.' } },
  { note: 'the model fails without a sentence', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: { writerError: '' } },
  { note: 'the model throws something that is not an error', destinationId: 'github:punkpeye/awesome-mcp-servers', answers: { writerThrows: 'broken' } },
  { note: 'a destination that refuses generated text', destinationId: 'github:ripienaar/free-for-dev', answers: reply('{"summary":"x"}') },
  { note: 'an entry already sent', destinationId: 'github:punkpeye/awesome-mcp-servers', state: 'sent', answers: reply('{"summary":"x"}') },
  { note: 'two refusals: already sent to a destination that refuses generated text', destinationId: 'github:ripienaar/free-for-dev', state: 'sent', answers: reply('{"summary":"x"}') },
  { note: 'two refusals: already sent to a destination no longer shipped', destinationId: 'directory:gone', state: 'sent', answers: reply('{"summary":"x"}') },
  { note: 'a destination no longer shipped', destinationId: 'directory:gone', answers: reply('{"summary":"x"}') },
  { note: 'an approved entry may still get one', destinationId: 'github:punkpeye/awesome-mcp-servers', state: 'approved', section: null, answers: reply('{"summary":"Short."}') },
];
