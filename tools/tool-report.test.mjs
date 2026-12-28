// SPDX-License-Identifier: Apache-2.0
// The report on recorded tools: one worked example per kind of mapping, each against the real record of the old server, and
// one planted failure per kind of difference. docs/agent-tools.md quotes the examples.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import test from 'node:test';
import { repository } from './lib/guard.mjs';
import { derivedInput, readRecord, toolReport } from './tool-report.mjs';

const { entries, calls } = await readRecord(repository);

const uuid = { type: 'string', format: 'uuid' };
const inPath = (name, schema = uuid) => ({ name, in: 'path', required: true, schema });
const inQuery = (name, schema, required = false) => ({ name, in: 'query', required, schema });
const inHeader = (name, schema, required = false) => ({ name, in: 'header', required, schema });
const jsonBody = (properties, required = []) => ({ required: true, content: { 'application/json': { schema: { type: 'object', properties, required } } } });
const project = { 'path.id': 'projectId' };

// Each operation as a module declares it, with the note that makes the old tool of it.
const examples = {
  'a path value under another name': {
    method: 'get', path: '/v1/projects/{id}', operation: { operationId: 'getProject', parameters: [inPath('id')] },
    note: { name: 'get_project', input: { rename: project } },
  },
  'a query value under another name': {
    method: 'get', path: '/v1/projects/{id}/content/transcript-options',
    operation: { operationId: 'getContentTranscriptOption', parameters: [inPath('id'), inQuery('run', uuid, true)] },
    note: { name: 'get_transcript_option', input: { rename: { 'path.id': 'projectId', 'query.run': 'runId' } } },
  },
  'a body member under another name, and a trimmed text': {
    method: 'post', path: '/v1/projects/{id}/content/sourced-headlines',
    operation: {
      operationId: 'addSourcedContentHeadline', parameters: [inPath('id')],
      requestBody: jsonBody({
        run: uuid,
        url: { type: 'string', format: 'uri', maxLength: 2048 },
        headline: { type: 'string', minLength: 1, maxLength: 160 },
        brief: { type: 'string', maxLength: 5000, description: 'Instructions for the writer.' },
      }, ['run', 'url']),
    },
    note: { name: 'add_sourced_headline', input: { rename: { 'path.id': 'projectId', 'body.run': 'runId' }, trim: ['headline'] } },
  },
  'an input sent as a header': {
    method: 'post', path: '/v1/projects/{id}/runs',
    operation: {
      operationId: 'startRun', parameters: [inPath('id'), inHeader('Idempotency-Key', { type: 'string', minLength: 1, maxLength: 100 }, true)],
      requestBody: jsonBody({
        providerId: { type: 'string', minLength: 1 },
        capability: { type: 'string', minLength: 1 },
        input: { type: 'object', additionalProperties: {} },
      }, ['providerId', 'capability', 'input']),
    },
    note: { name: 'run_research', input: { rename: { 'path.id': 'projectId', 'header.Idempotency-Key': 'requestKey' } } },
  },
  'a value the tool always adds': {
    method: 'post', path: '/v1/projects/{id}/outreach/{threadId}/replies',
    operation: {
      operationId: 'recordOutreachReply', parameters: [inPath('id'), inPath('threadId')],
      requestBody: jsonBody({
        text: { type: 'string', minLength: 1, maxLength: 20000 },
        receivedAt: { type: 'string', format: 'date-time' },
        origin: { type: 'string', enum: ['agent', 'person'] },
      }, ['text']),
    },
    note: { name: 'record_outreach_reply', input: { rename: project, constant: { 'body.origin': 'agent' } } },
  },
  'a value the note fills when the agent gives none': {
    method: 'get', path: '/v1/projects/{id}/dashboard',
    operation: { operationId: 'getDashboard', parameters: [inPath('id'), inQuery('days', { type: 'integer', minimum: 1, maximum: 365 })] },
    note: { name: 'get_dashboard', input: { rename: project, default: { days: 30 } } },
  },
  'a default of the schema': {
    method: 'get', path: '/v1/projects/{id}/alerts',
    operation: {
      operationId: 'listResearchAlerts',
      parameters: [inPath('id'), inQuery('limit', { type: 'integer', minimum: 1, maximum: 200, default: 25 }), inQuery('offset', { type: 'integer', minimum: 0, default: 0 })],
    },
    note: { name: 'list_research_alerts', input: { rename: project } },
  },
  'an empty object as the body': {
    method: 'post', path: '/v1/projects/{id}/ownership/check', operation: { operationId: 'checkProjectOwnership', parameters: [inPath('id')] },
    note: { name: 'check_site_ownership', input: { rename: project }, body: 'empty-object' },
  },
  'a query value on a DELETE': {
    method: 'delete', path: '/v1/projects/{id}/content/articles/{articleId}/tool',
    operation: { operationId: 'removeContentArticleTool', parameters: [inPath('id'), inPath('articleId'), inQuery('revision', { type: 'integer', minimum: 1 }, true)] },
    note: { name: 'remove_article_tool', input: { rename: project } },
  },
  'values of the operation the tool does not offer': {
    method: 'get', path: '/v1/projects',
    operation: { operationId: 'listProjects', parameters: [inQuery('limit', { type: 'integer', minimum: 1, maximum: 200, default: 50 }), inQuery('offset', { type: 'integer', minimum: 0, default: 0 })] },
    note: { name: 'list_projects', input: { hide: ['query.limit', 'query.offset'] } },
  },
  'inputs that differ on purpose': {
    method: 'post', path: '/v1/projects',
    operation: {
      operationId: 'createProject',
      requestBody: jsonBody({
        name: { type: 'string', minLength: 1, maxLength: 160 },
        domain: { type: 'string', minLength: 3, maxLength: 253 },
        market: { type: 'string', pattern: '^[A-Z]{2}$', default: 'US' },
        language: { type: 'string', pattern: '^[a-z]{2,3}(-[A-Z]{2})?$', default: 'en' },
      }, ['name', 'domain']),
    },
    note: {
      name: 'create_project',
      input: {
        trim: ['name', 'domain'],
        differs: { market: 'The API takes US when nothing is sent; the tool sends nothing.', language: 'The API takes en when nothing is sent; the tool sends nothing.' },
      },
    },
  },
  'a handler before the call': {
    method: 'patch', path: '/v1/providers/{id}/settings',
    operation: {
      operationId: 'patchProviderSettings', parameters: [inPath('id', { type: 'string', minLength: 1, maxLength: 96, pattern: '^[a-z0-9][a-z0-9.-]*$' })],
      requestBody: jsonBody({
        enabled: { type: 'boolean' },
        credentials: { type: 'object', propertyNames: { type: 'string', minLength: 1, maxLength: 96 },
          additionalProperties: { anyOf: [{ type: 'string', minLength: 1, maxLength: 16384 }, { type: 'null' }] } },
      }),
    },
    note: { name: 'update_provider_settings', input: { rename: { 'path.id': 'providerId', 'body.credentials': 'values' } }, handler: 'before' },
  },
};

function documentOf(chosen) {
  const paths = {};
  for (const { method, path, operation, note } of chosen) paths[path] = { ...paths[path], [method]: { ...operation, 'x-pinler-tool': note } };
  return { paths };
}

const reportOf = (...chosen) => toolReport({ document: documentOf(chosen), entries, calls });
const changed = (name, change) => {
  const example = structuredClone(examples[name]);
  change(example);
  return example;
};

for (const [kind, example] of Object.entries(examples)) {
  test('every recorded call is made again: ' + kind, () => {
    const { tools, problems } = reportOf(example);
    assert.deepEqual(problems, []);
    const [{ name, requests }] = tools;
    const recorded = calls.filter(({ tool }) => tool === name).length;
    assert.ok(recorded >= 3, name);
    const isHandled = Boolean(example.note.handler);
    assert.equal(isHandled ? requests.left : requests.equal, recorded);
  });
}

test('all examples together: what is explained is counted apart', () => {
  const { tools, problems } = reportOf(...Object.values(examples));
  assert.deepEqual(problems, []);
  const lines = tools.flatMap(({ schema }) => schema.lines);
  const explained = lines.filter(({ kind }) => kind === 'explained').map(({ input }) => input);
  assert.deepEqual(explained.toSorted(), ['days', 'language', 'market']);
  assert.equal(lines.filter(({ kind }) => kind === 'unexplained').length, 0);
  assert.deepEqual(lines.filter(({ kind }) => kind === 'text').map(({ input }) => input), []);
});

const refused = {
  'a difference nobody explained': [changed('a value the note fills when the agent gives none', (example) => { example.operation.parameters[1].schema.maximum = 30; }),
    'get_dashboard, input days, maximum: 365 in the record, 30 from the operation'],
  'an input required by the operation only': [changed('a value the tool always adds', (example) => { example.operation.requestBody.content['application/json'].schema.required.push('receivedAt'); }),
    'record_outreach_reply, input receivedAt, required: undefined in the record, true from the operation'],
  'an input the operation does not have': [changed('a path value under another name', (example) => { example.note.input.rename = {}; }),
    'get_project, input projectId, name: "there" in the record, undefined from the operation'],
  'an explanation of a difference that is not there': [changed('a path value under another name', (example) => { example.note.input.differs = { projectId: 'It is another.' }; }),
    'get_project explains a difference of projectId that is not there'],
  'an input without a place in the request': [changed('a query value under another name', (example) => { example.note.input.rename['query.run'] = 'run'; }),
    'get_transcript_option, request everything: the input runId has no place in the request'],
  'a body the old tool did not send': [changed('an empty object as the body', (example) => { delete example.note.body; }),
    'check_site_ownership, request everything: body none, the record {}'],
  'a text left untrimmed': [changed('a body member under another name, and a trimmed text', (example) => { example.note.input.trim = []; }),
    'add_sourced_headline, request everything: body {"run":"960e8d89-eeb2-469e-8441-7037d9d6792f","url":"https://example.com/page?a=1","headline":" headline & ä ","brief":" brief & ä "}, the record {"run":"960e8d89-eeb2-469e-8441-7037d9d6792f","url":"https://example.com/page?a=1","headline":"headline & ä","brief":" brief & ä "}'],
  'a constant left out': [changed('a value the tool always adds', (example) => { delete example.note.input.constant; }),
    'record_outreach_reply, request required: body {"text":" text & ä "}, the record {"text":" text & ä ","origin":"agent"}'],
  'another wait': [changed('a path value under another name', (example) => { example.note.wait_seconds = 100; }),
    'get_project, request everything: wait 100 s, the record 15 s'],
  'a default the note forgot': [changed('a value the note fills when the agent gives none', (example) => { delete example.note.input.default; }),
    'get_dashboard, request required: address /v1/projects/ec7273d2-e1fe-4607-8c59-75481e910a11/dashboard, the record /v1/projects/ec7273d2-e1fe-4607-8c59-75481e910a11/dashboard?days=30'],
};

for (const [name, [example, expected]] of Object.entries(refused)) {
  test('refuses ' + name, () => {
    const { problems } = reportOf(example);
    assert.ok(problems.includes(expected), JSON.stringify(problems, null, 2));
  });
}

test('a difference of a member named input belongs to that member', () => {
  const example = changed('an input sent as a header', (changing) => {
    changing.operation.requestBody.content['application/json'].schema.properties.input.maxProperties = 20;
    changing.note.input.differs = { input: 'The API takes at most 20 values.' };
  });
  const { tools, problems } = reportOf(example);
  assert.deepEqual(problems, []);
  assert.deepEqual(tools[0].schema.lines.map(({ input, kind }) => [input, kind]), [['input', 'explained']]);
});

test('the texts of the operation are counted apart and pass', () => {
  const example = changed('a path value under another name', (changing) => { changing.operation.parameters[0].description = 'The project.'; });
  const { tools, problems } = reportOf(example);
  assert.deepEqual(problems, []);
  assert.deepEqual(tools[0].schema.lines, [{ input: 'projectId', kind: 'text', line: 'projectId, description: undefined in the record, "The project." from the operation' }]);
});

// The operation and the note of crates/module-api/tests/tools.rs, written as the API document has them: the same schema comes out.
const printing = {
  paths: {
    '/v1/shelves/{id}/orders': {
      post: {
        operationId: 'printWords',
        parameters: [
          { name: 'id', in: 'path', required: true, description: 'The shelf.', schema: { type: 'string' } },
          { name: 'paper', in: 'query', required: false, schema: { type: ['string', 'null'] } },
          { name: 'Idempotency-Key', in: 'header', required: false, schema: { type: ['string', 'null'] } },
        ],
        requestBody: { required: true, content: { 'application/json': { schema: { $ref: '#/components/schemas/Order' } } } },
      },
    },
  },
  components: {
    schemas: {
      Order: {
        type: 'object',
        required: ['words', 'printer'],
        properties: {
          copies: { type: ['integer', 'null'], format: 'int32', minimum: 0, description: 'How many copies.' },
          printer: { type: 'string', description: 'The printer.' },
          words: { type: 'array', items: { $ref: '#/components/schemas/Word' }, description: 'What to print.' },
        },
      },
      Word: { type: 'object', required: ['text'], properties: { text: { type: 'string' } } },
    },
  },
};
const printWords = printing.paths['/v1/shelves/{id}/orders'].post;
const print = (more = {}) => ({
  name: 'print_words',
  input: {
    rename: { 'path.id': 'shelfId', 'header.Idempotency-Key': 'requestKey', ...more.rename },
    constant: { 'body.printer': 'front desk' },
    default: { copies: 1 },
    hide: ['query.paper', ...(more.hide ?? [])],
  },
  ...(more.handler && { handler: more.handler }),
});

test('the schema is derived as the server derives it', () => {
  const { schema, places, problems } = derivedInput(printing, printWords, print());
  assert.deepEqual(problems, []);
  assert.deepEqual(schema, {
    type: 'object',
    properties: {
      shelfId: { type: 'string', description: 'The shelf.' },
      requestKey: { type: ['string', 'null'] },
      copies: { type: ['integer', 'null'], format: 'int32', minimum: 0, description: 'How many copies.', default: 1 },
      words: { type: 'array', items: { $ref: '#/$defs/Word' }, description: 'What to print.' },
    },
    required: ['shelfId', 'words'],
    $defs: { Word: { type: 'object', required: ['text'], properties: { text: { type: 'string' } } } },
  });
  assert.deepEqual([...places], [['shelfId', 'path.id'], ['requestKey', 'header.Idempotency-Key'], ['copies', 'body.copies'], ['words', 'body.words']]);
});

test('a note that does not fit its operation is a problem, as for the server', () => {
  const problemsOf = (more) => derivedInput(printing, printWords, print(more)).problems;
  assert.deepEqual(problemsOf({ rename: { 'query.size': 'size' } }), ['the note of print_words names query.size: it is no value of the operation']);
  assert.equal(problemsOf({ rename: { 'body.words': 'shelfId' } }).length, 1);
  assert.deepEqual(problemsOf({ hide: ['body.words'] }), ['the note of print_words names body.words: it is hidden, although the operation needs it']);
  assert.deepEqual(problemsOf({ hide: ['body.words'], handler: 'instead' }), []);
});

// docs/agent-tools.md: its notes are the ones above, with the texts and marks of the record, and its calls are recorded ones.
const guide = (await readFile(join(repository, 'docs/agent-tools.md'), 'utf8')).replaceAll('\r\n', '\n');
const blocks = [...guide.matchAll(/^```(\w+) (note|call) (\w+)(?: (\w+))?\n([\s\S]*?)^```$/gm)]
  .map(([, language, kind, tool, way, text]) => ({ language, kind, tool, way, text }));
const marks = { read_only: 'readOnlyHint', destructive: 'destructiveHint', idempotent: 'idempotentHint', open_world: 'openWorldHint' };
const rustText = '("(?:[^"\\\\]|\\\\.)*")';
const rustValue = '("(?:[^"\\\\]|\\\\.)*"|-?\\d+(?:\\.\\d+)?|true|false)';
const kebab = (word) => word.replaceAll(/(?<=.)([A-Z])/g, '-$1').toLowerCase();

// The calls of a builder of `crates/plugin-api/src/tool.rs` that the guide uses, read into the form of the API document.
function noteOfRust(text) {
  const all = (pattern) => [...text.matchAll(new RegExp(pattern, 'g'))];
  const one = (pattern) => new RegExp(pattern).exec(text);
  const note = { name: one('ToolName::from_static\\("([^"]+)"\\)')[1] };
  const description = one('\\.description\\(\\s*' + rustText + '\\s*,?\\s*\\)');
  if (description) note.description = JSON.parse(description[1]);
  const hints = one('\\.hints\\(ToolHints::(reads|writes)\\(\\)((?:\\.\\w+\\((?:true|false)\\))*)\\)');
  if (hints) note.hints = { read_only: hints[1] === 'reads', ...Object.fromEntries([...hints[2].matchAll(/\.(\w+)\((true|false)\)/g)].map(([, mark, value]) => [mark, value === 'true'])) };
  const input = {
    rename: Object.fromEntries(all('\\.rename\\(Member::(\\w+)\\("([^"]*)"\\),\\s*"([^"]+)"\\)').map(([, place, name, to]) => [place + '.' + name, to])),
    constant: Object.fromEntries(all('\\.constant\\(Member::(\\w+)\\("([^"]*)"\\),\\s*' + rustValue + '\\)').map(([, place, name, value]) => [place + '.' + name, JSON.parse(value)])),
    default: Object.fromEntries(all('\\.default\\("([^"]+)",\\s*' + rustValue + '\\)').map(([, name, value]) => [name, JSON.parse(value)])),
    hide: all('\\.hide\\(Member::(\\w+)\\("([^"]*)"\\)\\)').map(([, place, name]) => place + '.' + name).toSorted(),
    trim: (one('\\.trim\\(&\\[([^\\]]*)\\]\\)')?.[1].match(/"[^"]*"/g) ?? []).map((word) => JSON.parse(word)).toSorted(),
    differs: Object.fromEntries(all('\\.differs\\(\\s*"([^"]+)",\\s*' + rustText + '\\s*,?\\s*\\)').map(([, name, reason]) => [name, JSON.parse(reason)])),
  };
  const isFilled = (value) => (Array.isArray(value) ? value.length > 0 : Object.keys(value).length > 0);
  const filled = Object.fromEntries(Object.entries(input).filter(([, value]) => isFilled(value)));
  if (Object.keys(filled).length > 0) note.input = filled;
  const body = one('\\.body\\(ToolBody::(\\w+)\\)');
  if (body) note.body = kebab(body[1]);
  const handler = one('\\.handler\\(HandlerTurn::(\\w+)\\)');
  if (handler) note.handler = handler[1].toLowerCase();
  return note;
}

// What a note maps, with its lists in the order the API document keeps them.
function mappingOf({ input = {}, body, handler }) {
  const sorted = Object.fromEntries(Object.entries(input).map(([name, value]) => [name, Array.isArray(value) ? value.toSorted() : value]));
  return { input: sorted, body, handler };
}

test('the guide shows the note of every example, with the text and the marks of the record', () => {
  const notes = blocks.filter(({ language, kind }) => language === 'rust' && kind === 'note');
  const byTool = new Map(Object.values(examples).map((example) => [example.note.name, example]));
  assert.deepEqual(notes.map(({ tool }) => tool).toSorted(), [...byTool.keys()].toSorted());
  for (const { tool, text } of notes) {
    const { name, description, hints, ...mapping } = noteOfRust(text);
    const entry = entries.get(tool);
    assert.equal(name, tool);
    assert.deepEqual(mappingOf(mapping), mappingOf(byTool.get(tool).note), tool);
    assert.equal(description, entry.description, tool);
    const given = Object.entries(hints).map(([hint, value]) => [marks[hint], value]);
    assert.deepEqual(Object.fromEntries(given), entry.annotations, tool);
  }
});

test('the note of the guide in JSON is what its Rust writes', () => {
  const shown = blocks.filter(({ language, kind }) => language === 'json' && kind === 'note');
  assert.ok(shown.length > 0);
  for (const { tool, text } of shown) {
    const rust = blocks.find((block) => block.language === 'rust' && block.kind === 'note' && block.tool === tool);
    assert.deepEqual(JSON.parse(text), { ...noteOfRust(rust.text), refusal: 'api' }, tool);
  }
});

test('every call the guide shows is a recorded one', () => {
  const shown = blocks.filter(({ kind }) => kind === 'call');
  assert.ok(shown.length >= 10);
  for (const { tool, way, text } of shown) {
    const recorded = calls.find((call) => call.tool === tool && call.way === way);
    assert.deepEqual(JSON.parse(text), { input: recorded.input, request: recorded.requests.at(-1) }, tool + ', ' + way);
  }
});
