// SPDX-License-Identifier: Apache-2.0
// What the old chat of a project answers (`apps/web/src/app/api/assistant/[projectId]/route.ts`): each refusal in its
// order, the nine replies with and without data, and each way the workspace model answers. The API and the model are
// stand-ins that answer what a case gives them and write down what they were asked; nothing leaves this machine.
import { createHash } from 'node:crypto';
import { webLoader } from './web.mjs';

const site = 'https://pinler.test';
const api = 'http://api.test/v1/';
const modelOrigin = 'https://model.test';
const projectId = 'g24-project';
const key = 'g24-key';
const session = 'g24-session';
const workspaceRef = 'b'.repeat(64);
const settingNames = ['PINLER_API_URL', 'PINLER_PUBLIC_URL', 'PINLER_WEB_SESSION_SECRET', 'PINLER_CHAT_MODELS', 'PINLER_CHAT_WORKSPACES', 'NODE_ENV'];
const keptHeaders = ['authorization', 'x-pinler-workspace', 'content-type'];

const keyModels = JSON.stringify({ [createHash('sha256').update(key).digest('hex')]: { model: 'model-a', origin: modelOrigin } });
const workspaceModels = JSON.stringify({ [workspaceRef]: { model: 'model-w', origin: modelOrigin } });

const project = { id: projectId, name: 'Tea shop', domain: 'example.com' };
const projectAnswer = { status: 200, body: project };
const inWorkspace = { status: 200, body: { ...project, workspaceRef } };

const evidence = (status, returned, runId = 'run-1', index = 3) => ({ runId, index, returned, status, observedAt: '2026-06-10T08:00:00.000Z',
  dateSource: 'supplier' });
const rank = (keyword, latestPosition, latestEvidence, samples = 3) => ({ providerId: 'serpapi', series: 'a'.repeat(64), keyword, samples,
  rankedSamples: latestPosition === null ? 0 : 2, bestPosition: latestPosition, latestPosition, ...(latestEvidence ? { latestEvidence } : {}) });
const coverage = (engine, cited, citationKnown, mentioned, mentionKnown, noAnswer) => ({ engine, cited, citationKnown, mentioned, mentionKnown,
  ...(noAnswer === undefined ? {} : { noAnswer }) });

const answers = {
  dashboard: { days: 30, runCounts: { queued: 1, running: 2, completed: 17, failed: 3 },
    answerCoverage: [coverage('Engine A', 2, 5, 3, 4, 1), coverage(null, 0, 0, 0, 0), coverage('Engine B', 1, 1, 1, 1, 0),
      coverage('東京 engine', 4, 9, 0, 9), coverage('Fifth engine', 1, 1, 1, 1)],
    organicRanks: [rank('tea shop', 4, evidence('ranked', null)), rank('green tea', null, evidence('outside-observed', 1, 'run 2/x', 0)),
      rank('matcha', null), rank('fourth keyword', 1, evidence('ranked', null))] },
  dashboardStates: { days: 30, runCounts: { queued: 0, running: 0, completed: 0, failed: 0 }, answerCoverage: [],
    organicRanks: [rank('found', null, evidence('found-without-position', null)), rank('empty', null, evidence('empty-results', 0)),
      rank('partial', null, evidence('partial-results', 4), 1)] },
  dashboardStatesMore: { days: 30, runCounts: { queued: 0, running: 1, completed: 1, failed: 0 }, answerCoverage: [coverage('Engine A', 0, 0, 0, 0, 2)],
    organicRanks: [rank('outside 8', null, evidence('outside-observed', 8)), rank('unknown', null, evidence('unknown', null)), rank('one sample', 9, evidence('ranked', null), 1)] },
  dashboardEmpty: { days: 30, runCounts: { queued: 0, running: 0, completed: 0, failed: 0 }, answerCoverage: [], organicRanks: [] },
  gaps: { totalGroups: 9, coverage: { 'missing-list': 4, 'partial-list': 0, 'owned-cited': 2 }, groups: [
    { question: 'Who sells tea?', samples: 1, evidence: [{ runId: 'run-1', citationIndex: 2, citationHost: 'rival.example' }] },
    { question: 'Best tea shop near me', samples: 2, evidence: [{ runId: 'run 2/x', citationIndex: 0, citationHost: null }] },
    { question: '東京でお茶', samples: 3, evidence: [{ runId: 'run-3', citationIndex: null, citationHost: 'rival.example' }] },
    { question: 'Is matcha healthy?', samples: 0, evidence: [] }] },
  gapsEmpty: { totalGroups: 0, coverage: { 'missing-list': 0, 'partial-list': 7 }, groups: [] },
  audits: { items: [
    { id: 'audit-1', createdAt: '2026-06-10T08:30:00.000Z', scope: { startUrl: 'https://example.com/' }, status: 'completed', coverage: 'recorded-scope', findings: 12, inspected: 50 },
    { id: 'audit 2/x', createdAt: '2026-06-01T23:59:59.999Z', scope: {}, status: 'failed', coverage: 'unavailable', findings: null, inspected: null },
    { id: 'audit-3', createdAt: '2026-05-01T00:00:00.000Z', scope: { startUrl: '' }, status: 'completed', coverage: 'partial', findings: 0, inspected: 1 },
    { id: 'audit-4', createdAt: '2026-04-01T12:00:00.000Z', scope: { startUrl: 'https://example.com/blog' }, status: 'running', coverage: 'snapshot', findings: 1, inspected: 0 }] },
  auditsEmpty: { items: [] },
  actions: [{ title: 'Add a pricing page', priority: 'high', status: 'in_progress', runId: 'run-1' },
    { title: 'Fix the titles', priority: 'low', status: 'open', runId: 'run/2' },
    { title: 'Answer the tea question', priority: 'medium', status: 'verified', runId: 'run-3' },
    { title: 'A fourth action', priority: 'medium', status: 'dismissed', runId: 'run-4' }],
  watchlist: [{ id: 'watch-1', name: 'Weekly ranks', kind: 'rank', capability: 'rank' }, { id: 'watch-2', name: 'Answers', kind: 'answers', capability: 'answers' },
    { id: 'watch-3', name: 'Sources by month', kind: 'market', capability: 'market-history' }, { id: 'watch-4', name: 'Something new', kind: 'x', capability: 'brand-new-thing' }],
  briefs: [{ id: 'brief-1', title: 'Tea brief' }, { id: 'brief 2/x', title: '東京 brief' }],
  runs: [
    { id: 'run-1', capability: 'answers', status: 'completed', createdAt: '2026-06-14T10:00:00.000Z', observations: [
      { kind: 'answer', label: 'Who sells tea?', value: 'Green tea from Example.' },
      { kind: 'citation', label: 'Page', value: null, url: 'https://rival.example/Tea' },
      { kind: 'rank', label: 'tea shop', value: 4 },
      { kind: 'answer', label: 'L'.repeat(150) + ' tea', value: 'V'.repeat(300) + ' tea' }] },
    { id: 'run 2/x', capability: 'rank', status: 'failed', createdAt: '2026-06-13T10:00:00.000Z', observations: [] },
    { id: 'run-3', capability: 'local-grid', status: 'running', createdAt: '2026-06-12T10:00:00.000Z', observations: [] },
    { id: 'run-4', capability: 'brand-new-thing', status: 'completed', createdAt: '2026-06-11T10:00:00.000Z', observations: [
      { kind: 'mention', label: '東京でお茶', value: 1 }] },
    { id: 'run-5', capability: 'answers', status: 'completed', createdAt: '2026-06-10T10:00:00.000Z', observations: Array.from({ length: 10 },
      (_, index) => ({ kind: 'answer', label: 'Tea answer ' + index, value: index })) },
    { id: 'run-6', capability: 'answers', status: 'completed', createdAt: '2026-06-09T10:00:00.000Z', observations: [] }],
  // Find cuts a label at 100 and a value at 180 code units; here both cuts fall inside an emoji.
  cutRuns: [{ id: 'run-7', capability: 'answers', status: 'completed', createdAt: '2026-06-08T10:00:00.000Z', observations: [
    { kind: 'answer', label: 'L'.repeat(99) + '🍵 tea', value: 'V'.repeat(179) + '🍵 tea' },
    { kind: 'answer', label: 'L'.repeat(98) + '🍵 tea', value: 'V'.repeat(178) + '🍵 tea' }] }],
};

// A text of exactly `length` code units, so a limit case cannot drift when its parts change.
function exactly(text, length) {
  if (text.length !== length) throw new Error('A limit case has ' + text.length + ' code units instead of ' + length + '.');
  return text;
}

const padded = (pad) => JSON.stringify({ action: 'newResearch', pad });

const read = (path, body, status = 200) => ({ ['projects/' + projectId + path]: { status, body } });
const withProject = (more = {}) => ({ ['projects/' + projectId]: projectAnswer, ...more });
const asked = (action, term) => ({ action, ...(term === undefined ? {} : { term }) });
const ask = (question, extra = {}) => ({ action: 'ask', allowModel: true, question, ...extra });
const modelSays = (content) => ({ status: 200, body: { message: { role: 'assistant', content: typeof content === 'string' ? content : JSON.stringify(content) } } });

// The requests a browser sends, with what the API and the model answer. `credential` is sealed or set as a cookie here.
function caseList() {
  const post = (body, extra = {}) => ({ method: 'POST', origin: site, credential: { key }, body, ...extra });
  const reply = (name, body, apiAnswers, extra = {}) => [name, { request: post(body), api: withProject(apiAnswers), ...extra }];
  const modelCase = (name, model, question = 'How visible is the shop?', extra = {}) => [name, { request: post(ask(question, extra)),
    api: withProject({ ...read('/dashboard?days=30', answers.dashboard), ...read('/runs?limit=8', answers.runs) }), model, settings: { models: keyModels } }];
  return [
    // Every refusal, in the order the route checks them.
    ['a post without an origin', { request: post(asked('runs'), { origin: null }), api: withProject() }],
    ['a post from another origin', { request: post(asked('runs'), { origin: 'https://elsewhere.test' }), api: withProject() }],
    ['a post from the same host on another port', { request: post(asked('runs'), { origin: 'https://pinler.test:8443' }), api: withProject() }],
    ['no origin and no credential: the origin first', { request: post(asked('runs'), { origin: null, credential: null }), api: withProject() }],
    ['no credential', { request: post(asked('runs'), { credential: null }), api: withProject() }],
    ['a sealed cookie that does not open', { request: post(asked('runs'), { credential: { sealed: 'not-a-sealed-value' } }), api: withProject() }],
    ['no credential and an unknown project: the credential first', { request: post(asked('runs'), { credential: null, projectId: 'a b' }), api: withProject() }],
    ['a project id with a space', { request: post(asked('runs'), { projectId: 'a b' }), api: withProject() }],
    ['a project id of 96 characters', { request: post(asked('newResearch'), { projectId: 'p'.repeat(96) }), api: { ['projects/' + 'p'.repeat(96)]: projectAnswer } }],
    ['a project id of 97 characters', { request: post(asked('runs'), { projectId: 'p'.repeat(97) }), api: withProject() }],
    ['a project id with a dot', { request: post(asked('runs'), { projectId: 'g24.project' }), api: withProject() }],
    ['a project id with an accented letter', { request: post(asked('runs'), { projectId: 'g24-café' }), api: withProject() }],
    ['a project id in CJK', { request: post(asked('runs'), { projectId: 'g24-茶' }), api: withProject() }],
    ['the API refuses the credential', { request: post(asked('runs')), api: { ['projects/' + projectId]: { status: 401, body: { message: 'x' } } } }],
    ['the API does not know the project', { request: post(asked('runs')), api: { ['projects/' + projectId]: { status: 404, body: { message: 'x' } } } }],
    ['the API forbids the project', { request: post(asked('runs')), api: { ['projects/' + projectId]: { status: 403, body: { message: 'x' } } } }],
    ['the API fails', { request: post(asked('runs')), api: { ['projects/' + projectId]: { status: 500, body: { message: 'x' } } } }],
    ['the API cannot be reached', { request: post(asked('runs')), api: {} }],
    ['the API answers with no JSON', { request: post(asked('runs')), api: { ['projects/' + projectId]: { status: 200, body: 'not json' } } }],
    ['a read after the project fails', { request: post(asked('visibility')), api: withProject(read('/dashboard?days=30', { message: 'x' }, 500)) }],
    ['a read after the project is refused', { request: post(asked('visibility')), api: withProject(read('/dashboard?days=30', { message: 'x' }, 401)) }],
    ['a declared length above 8192', { request: post(asked('runs'), { contentLength: '8193' }), api: withProject() }],
    ['a declared length of 8192', { request: post(asked('newResearch'), { contentLength: '8192' }), api: withProject() }],
    ['a declared length that is no number', { request: post(asked('newResearch'), { contentLength: 'many' }), api: withProject() }],
    ['a body of 8193 characters', { request: post(JSON.stringify({ action: 'newResearch', pad: 'x'.repeat(8160) })), api: withProject() }],
    ['a body of 8192 characters', { request: post(exactly(padded('x'.repeat(8159)), 8192)), api: withProject() }],
    ['a body of 8192 characters in CJK', { request: post(exactly(padded('茶'.repeat(8159)), 8192)), api: withProject() }],
    ['a body of 8192 characters in CJK with its length in bytes declared', { request: post(exactly(padded('茶'.repeat(8159)), 8192),
      { contentLength: String(Buffer.byteLength(padded('茶'.repeat(8159)))) }), api: withProject() }],
    ['a body of 8193 characters in CJK', { request: post(exactly(padded('茶'.repeat(8160)), 8193)), api: withProject() }],
    ['a body of 8193 characters that is no JSON: the length first', { request: post('x'.repeat(8193)), api: withProject() }],
    ['a body that is no JSON', { request: post('{action'), api: withProject() }],
    ['a body that is no JSON to a project the API refuses: the API first', { request: post('{action'),
      api: { ['projects/' + projectId]: { status: 401, body: { message: 'x' } } } }],
    ['a body that is no JSON to a project the API does not know: the API first', { request: post('{action'),
      api: { ['projects/' + projectId]: { status: 404, body: { message: 'x' } } } }],
    ['an empty body', { request: post(''), api: withProject() }],
    ['a body that is null', { request: post('null'), api: withProject() }],
    ['a body that is a list', { request: post('[]'), api: withProject() }],
    ['a body that is a number', { request: post('7'), api: withProject() }],
    ['an unknown action', { request: post(asked('delete')), api: withProject() }],
    ['no action', { request: post({}), api: withProject() }],
    ['an action from the prototype', { request: post(asked('toString')), api: withProject() }],
    ['find without a term', { request: post(asked('find')), api: withProject() }],
    ['find with a blank term', { request: post(asked('find', '   ')), api: withProject() }],
    ['a term that is no text', { request: post(asked('runs', 7)), api: withProject() }],
    ['a term of 161 characters', { request: post(asked('runs', 't'.repeat(161))), api: withProject() }],
    ['a term of 160 characters', { request: post(asked('newResearch', 't'.repeat(160))), api: withProject() }],
    ['a term null counts as none', { request: post(asked('newResearch', null)), api: withProject() }],
    ['ask without a workspace model', { request: post(ask('How visible is the shop?')), api: withProject() }],
    ['ask without a model and without consent: the model first', { request: post({ action: 'ask' }), api: withProject() }],
    ['ask without consent', { request: post(ask('How visible?', { allowModel: undefined })), api: withProject(), settings: { models: keyModels } }],
    ['ask with consent as text', { request: post(ask('How visible?', { allowModel: 'true' })), api: withProject(), settings: { models: keyModels } }],
    ['ask without a question', { request: post(ask(undefined)), api: withProject(), settings: { models: keyModels } }],
    ['ask with a blank question', { request: post(ask('   ')), api: withProject(), settings: { models: keyModels } }],
    ['ask with a question of 801 characters', { request: post(ask('q'.repeat(801))), api: withProject(), settings: { models: keyModels } }],
    ['ask with a question of 801 code units in emoji', { request: post(ask(exactly('🍵'.repeat(400) + 'q', 801))), api: withProject(),
      settings: { models: keyModels } }],
    ['ask with a question of 801 CJK characters', { request: post(ask('茶'.repeat(801))), api: withProject(), settings: { models: keyModels } }],
    ['ask with earlier questions that are no list', { request: post(ask('How visible?', { previous: 'x' })), api: withProject(), settings: { models: keyModels } }],
    ['ask with four earlier questions', { request: post(ask('How visible?', { previous: ['a', 'b', 'c', 'd'] })), api: withProject(), settings: { models: keyModels } }],
    ['ask with an earlier question of 801 characters', { request: post(ask('How visible?', { previous: ['q'.repeat(801)] })), api: withProject(), settings: { models: keyModels } }],
    ['ask with an earlier question of 801 code units in emoji', { request: post(ask('How visible?', { previous: [exactly('🍵'.repeat(400) + 'q', 801)] })),
      api: withProject(), settings: { models: keyModels } }],
    ['ask with an earlier question that is no text', { request: post(ask('How visible?', { previous: [7] })), api: withProject(), settings: { models: keyModels } }],
    ['ask with earlier questions null counts as none', { request: post(ask('How visible?', { previous: null })), api: withProject(read('/runs?limit=8', [])),
      model: modelSays({ action: 'runs', term: '' }), settings: { models: keyModels } }],
    // Reading whether a model is set, with each kind of credential.
    ['read with an integration key and no model', { request: { method: 'GET', origin: null, credential: { key } }, api: withProject() }],
    ['read with an integration key and its model', { request: { method: 'GET', origin: null, credential: { key } }, api: withProject(), settings: { models: keyModels } }],
    ['read with a session in a workspace with its model', { request: { method: 'GET', origin: null, credential: { session, workspace: 'team-tea' } },
      api: { ['projects/' + projectId]: inWorkspace }, settings: { workspaces: workspaceModels } }],
    ['read with a session in a workspace without a model', { request: { method: 'GET', origin: null, credential: { session } }, api: { ['projects/' + projectId]: inWorkspace } }],
    ['read with a session and a workspace ref that is no hash', { request: { method: 'GET', origin: null, credential: { session } },
      api: { ['projects/' + projectId]: { status: 200, body: { ...project, workspaceRef: 'not-a-hash' } } }, settings: { workspaces: workspaceModels } }],
    ['read with an integration key: the workspace model does not count', { request: { method: 'GET', origin: null, credential: { key } },
      api: { ['projects/' + projectId]: inWorkspace }, settings: { workspaces: workspaceModels } }],
    ['read with a session and a chosen workspace that is no name', { request: { method: 'GET', origin: null, credential: { session, workspace: 'Not A Name!' } },
      api: withProject() }],
    // The nine replies, with data and without.
    reply('new research', asked('newResearch'), {}),
    reply('visibility', asked('visibility'), read('/dashboard?days=30', answers.dashboard)),
    reply('visibility with three rank states', asked('visibility'), read('/dashboard?days=30', answers.dashboardStates)),
    reply('visibility with three more rank states', asked('visibility'), read('/dashboard?days=30', answers.dashboardStatesMore)),
    reply('visibility without data', asked('visibility'), read('/dashboard?days=30', answers.dashboardEmpty)),
    reply('topic gaps', asked('topicGaps'), read('/reports/answer-topic-gaps?limit=3&evidenceLimit=1', answers.gaps)),
    reply('topic gaps without data', asked('topicGaps'), read('/reports/answer-topic-gaps?limit=3&evidenceLimit=1', answers.gapsEmpty)),
    reply('audit history', asked('auditHistory'), read('/audit-history?limit=4', answers.audits)),
    reply('audit history without data', asked('auditHistory'), read('/audit-history?limit=4', answers.auditsEmpty)),
    reply('actions', asked('actions'), read('/actions?limit=8', answers.actions)),
    reply('actions without data', asked('actions'), read('/actions?limit=8', [])),
    reply('watchlist', asked('watchlist'), read('/watchlist?limit=8', answers.watchlist)),
    reply('watchlist without data', asked('watchlist'), read('/watchlist?limit=8', [])),
    reply('briefs', asked('briefs'), read('/briefs?limit=8', answers.briefs)),
    reply('briefs without data', asked('briefs'), read('/briefs?limit=8', [])),
    reply('runs', asked('runs'), read('/runs?limit=8', answers.runs)),
    reply('runs without data', asked('runs'), read('/runs?limit=8', [])),
    reply('runs with a term that is ignored', asked('runs', 'tea'), read('/runs?limit=8', answers.runs)),
    reply('find in labels, values and addresses, at most eight', asked('find', 'TEA'), read('/runs?limit=8', answers.runs)),
    reply('find with spaces around the term', asked('find', '  green  '), read('/runs?limit=8', answers.runs)),
    reply('find in a value that is a number', asked('find', '4'), read('/runs?limit=8', answers.runs)),
    reply('find text outside Latin', asked('find', '東京'), read('/runs?limit=8', answers.runs)),
    reply('find the word Unavailable of a missing value', asked('find', 'unavailable'), read('/runs?limit=8', answers.runs)),
    reply('find with no match', asked('find', 'coffee'), read('/runs?limit=8', answers.runs)),
    reply('find without runs', asked('find', 'tea'), read('/runs?limit=8', [])),
    reply('find cuts a label and a value inside an emoji', asked('find', 'tea'), read('/runs?limit=8', answers.cutRuns)),
    ['a session sends its workspace to the API', { request: post(asked('briefs'), { credential: { session, workspace: 'team-tea' } }),
      api: withProject(read('/briefs?limit=8', answers.briefs)) }],
    ['a session in its own workspace', { request: post(asked('briefs'), { credential: { session } }), api: withProject(read('/briefs?limit=8', [])) }],
    // Each way the workspace model answers.
    modelCase('the model picks visibility', modelSays({ action: 'visibility', term: '' })),
    modelCase('the model picks runs and a term', modelSays({ action: 'runs', term: 'ignored' })),
    modelCase('the model picks find with a term of the question', modelSays({ action: 'find', term: '  VISIBLE ' })),
    modelCase('the model picks find with a term not in the question', modelSays({ action: 'find', term: 'coffee' })),
    modelCase('the model picks find with a blank term', modelSays({ action: 'find', term: ' ' })),
    modelCase('the model picks an unknown action', modelSays({ action: 'delete', term: '' })),
    modelCase('the model picks ask', modelSays({ action: 'ask', term: '' })),
    modelCase('the model gives a term of 161 characters', modelSays({ action: 'runs', term: 't'.repeat(161) })),
    modelCase('the model gives a term of 160 characters', modelSays({ action: 'runs', term: 't'.repeat(160) })),
    modelCase('the model gives a term that is no text', modelSays({ action: 'runs', term: 7 })),
    modelCase('the model leaves the term out', modelSays({ action: 'runs' })),
    modelCase('the model adds a field', modelSays({ action: 'runs', term: '', why: 'x' })),
    modelCase('the model answers with no JSON', modelSays('runs')),
    modelCase('the model answers JSON null', modelSays('null')),
    modelCase('the model answers a list', modelSays('[]')),
    modelCase('the model answers 1200 characters', modelSays(JSON.stringify({ action: 'runs', term: '' }).padEnd(1200, ' '))),
    modelCase('the model answers 1201 characters', modelSays(JSON.stringify({ action: 'runs', term: '' }).padEnd(1201, ' '))),
    modelCase('the model answers without a message', { status: 200, body: { done: true } }),
    modelCase('the model answers with content that is no text', { status: 200, body: { message: { content: { action: 'runs', term: '' } } } }),
    modelCase('the model fails', { status: 500, body: { error: 'x' } }),
    modelCase('the model cannot be reached', 'unreachable'),
    modelCase('the model is slow', 'slow'),
    modelCase('the model gets the earlier questions', modelSays({ action: 'runs', term: '' }), 'And the runs?',
      { previous: ['How visible is the shop?', '東京でお茶'] }),
    modelCase('the question is trimmed before the model', modelSays({ action: 'find', term: 'shop' }), '  Find the shop  '),
    // The limits of a question on their accepted side, in ASCII, emoji and CJK; lengths count UTF-16 code units.
    modelCase('a question of 800 characters', modelSays({ action: 'runs', term: '' }), 'q'.repeat(800)),
    modelCase('a question of 800 code units in emoji', modelSays({ action: 'runs', term: '' }), exactly('🍵'.repeat(400), 800)),
    modelCase('a question of 800 CJK characters', modelSays({ action: 'runs', term: '' }), '茶'.repeat(800)),
    modelCase('three earlier questions', modelSays({ action: 'runs', term: '' }), 'How visible?', { previous: ['a', 'b', 'c'] }),
    modelCase('an earlier question of 800 characters', modelSays({ action: 'runs', term: '' }), 'How visible?', { previous: ['q'.repeat(800)] }),
    modelCase('an earlier question of 800 code units in emoji', modelSays({ action: 'runs', term: '' }), 'How visible?',
      { previous: [exactly('🍵'.repeat(400), 800)] }),
    modelCase('three earlier questions of 800 CJK characters', modelSays({ action: 'runs', term: '' }), 'How visible?',
      { previous: ['茶'.repeat(800), '茶'.repeat(800), '茶'.repeat(800)] }),
    ['a session asks its workspace model', { request: post(ask('Which actions are open?'), { credential: { session } }),
      api: { ['projects/' + projectId]: inWorkspace, ...read('/actions?limit=8', answers.actions) }, model: modelSays({ action: 'actions', term: '' }),
      settings: { workspaces: workspaceModels } }],
  ];
}

function cookieHeader(credential, seal) {
  if (!credential) return undefined;
  if (credential.sealed) return 'pinler_session=' + credential.sealed;
  if (credential.key) return 'pinler_session=' + seal(credential.key);
  const parts = ['pinler-id.session_token=' + credential.session];
  if (credential.workspace) parts.push('pinler_workspace=' + encodeURIComponent(credential.workspace));
  return parts.join('; ');
}

function requestOf(NextRequest, seal, request) {
  const headers = new Headers();
  if (request.origin) headers.set('origin', request.origin);
  const cookie = cookieHeader(request.credential, seal);
  if (cookie) headers.set('cookie', cookie);
  const body = typeof request.body === 'string' ? request.body : JSON.stringify(request.body);
  const hasBody = request.method === 'POST' && request.body !== undefined;
  if (hasBody) headers.set('content-type', 'application/json');
  const address = site + '/api/assistant/' + encodeURIComponent(request.projectId ?? projectId);
  const made = new NextRequest(address, { method: request.method, headers, ...(hasBody ? { body } : {}) });
  // A declared length the body does not have cannot travel in a real request, so it is set on the request read here.
  if (request.contentLength !== undefined) made.headers.set('content-length', request.contentLength);
  return made;
}

function callOf(url, init) {
  const headers = new Headers(init.headers);
  const kept = Object.fromEntries(keptHeaders.filter((name) => headers.has(name)).map((name) => [name, headers.get(name)]));
  const call = { url, method: init.method ?? 'GET', headers: kept };
  if (init.body !== undefined) call.body = JSON.parse(init.body);
  if (init.redirect) call.redirect = init.redirect;
  return call;
}

// An answer that never comes: the old route's own time limit ends it. The limit's timer does not keep Node running, so an
// interval does until then.
function never(signal) {
  const awake = setInterval(() => {}, 1000);
  return new Promise((_, fail) => signal.addEventListener('abort', () => {
    clearInterval(awake);
    fail(signal.reason);
  }));
}

// The API and the model in one: each address answers what the case gave it, and every call is written down.
function standIn(apiAnswers, model, calls) {
  return async (address, init = {}) => {
    const url = String(address);
    calls.push(callOf(url, init));
    const answer = url.startsWith(modelOrigin) ? model : apiAnswers[url.slice(api.length)];
    if (answer === undefined || answer === null || answer === 'unreachable') throw new TypeError('fetch failed');
    if (answer === 'slow') return never(init.signal);
    const text = typeof answer.body === 'string' ? answer.body : JSON.stringify(answer.body);
    return new Response(text, { status: answer.status, headers: { 'content-type': 'application/json' } });
  };
}

// A reply that carries half of an emoji pair is kept as the text the route sent: read back, it would hold half a
// character, which a file in UTF-8 cannot keep.
async function settled(response) {
  const text = await response.text();
  const head = { status: response.status, cacheControl: response.headers.get('cache-control') };
  let body = text;
  try {
    body = JSON.parse(text);
  } catch {
    // A body that is no JSON is kept as text.
  }
  const holdsHalf = /(?<!\\)(?:\\\\)*\\ud[89a-f][0-9a-f]{2}/i.test(text);
  if (holdsHalf) return { ...head, bodyText: text };
  return { ...head, body };
}

async function answerOf(route, NextRequest, seal, input) {
  const calls = [];
  const realFetch = globalThis.fetch;
  process.env.PINLER_CHAT_MODELS = input.settings?.models ?? '';
  process.env.PINLER_CHAT_WORKSPACES = input.settings?.workspaces ?? '';
  globalThis.fetch = standIn(input.api ?? {}, input.model, calls);
  try {
    const request = requestOf(NextRequest, seal, input.request);
    const handle = input.request.method === 'GET' ? route.GET : route.POST;
    const response = await handle(request, { params: Promise.resolve({ projectId: input.request.projectId ?? projectId }) });
    return { ...(await settled(response)), calls };
  } finally {
    globalThis.fetch = realFetch;
  }
}

function caseText(name, input, output) {
  return JSON.stringify({ name, input, output });
}

export async function chatFile(tools) {
  const loader = await webLoader(tools.oldPath(''));
  const before = Object.fromEntries(settingNames.map((name) => [name, process.env[name]]));
  Object.assign(process.env, { PINLER_API_URL: api, PINLER_PUBLIC_URL: site, PINLER_WEB_SESSION_SECRET: 'g24-made-up-secret-of-more-than-32-chars',
    NODE_ENV: 'test' });
  try {
    const route = await loader.load('apps/web/src/app/api/assistant/[projectId]/route.ts');
    const { seal } = await loader.load('apps/web/src/lib/server-session.mjs');
    const { NextRequest } = loader.require('next/server');
    const lines = [];
    for (const [name, input] of caseList()) lines.push(caseText(name, input, await answerOf(route, NextRequest, seal, input)));
    const from = ['apps/web/src/app/api/assistant/[projectId]/route.ts', 'apps/web/src/lib/assistant-research.ts', 'apps/web/src/lib/assistant-model.ts',
      'apps/web/src/lib/api-server.ts', 'apps/web/src/lib/browser-auth.ts'];
    const note = 'The API answers at ' + api + ' and the model at ' + modelOrigin + '/api/chat; `credential.key` is an integration key in the '
      + 'sealed cookie, `credential.session` a session cookie. `calls` are the requests the old route sent, in order.';
    tools.file('web-chat.json', '{\n"from": ' + JSON.stringify(from) + ',\n"note": ' + JSON.stringify(note) + ',\n"cases": [\n'
      + lines.join(',\n') + '\n]\n}\n');
    return { 'web-chat': lines.length };
  } finally {
    for (const [name, value] of Object.entries(before)) {
      if (value === undefined) delete process.env[name];
      else process.env[name] = value;
    }
  }
}
