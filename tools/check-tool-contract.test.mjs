// SPDX-License-Identifier: Apache-2.0
// A tree in order, and one planted failure per rule of tools/check-tool-contract.mjs.
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { checkToolContract } from './check-tool-contract.mjs';

const input = () => ({
  $schema: 'http://json-schema.org/draft-07/schema#',
  type: 'object',
  properties: {
    projectId: { type: 'string', format: 'uuid' },
    limit: { type: 'integer', minimum: 1, maximum: 200 },
    kind: { type: 'string', enum: ['page', 'domain'] },
    either: { anyOf: [{ type: 'number' }, { type: 'string', maxLength: 10 }] },
    input: { anyOf: [{ type: 'number' }, { type: 'string', maxLength: 10 }] },
  },
  required: ['projectId'],
});

// The tools the document declares take nothing, as their operations; the one to come has inputs that may change.
const nothing = () => ({ $schema: 'http://json-schema.org/draft-07/schema#', type: 'object', properties: {} });
const entry = (name, operationId, description, annotations, inputSchema = nothing()) =>
  ({ operationId, name, description, inputSchema, annotations, execution: { taskSupport: 'forbidden' } });

const recorded = () => ({
  list_words: entry('list_words', 'listWords', 'List the words of a project.', { readOnlyHint: true }),
  add_word: entry('add_word', 'addWord', 'Add a word. A person reads it first.', { readOnlyHint: false, destructiveHint: false, idempotentHint: true }),
  remove_word: entry('remove_word', 'removeWord', 'Remove a word.', { readOnlyHint: false, destructiveHint: true }),
  share_words: entry('share_words', 'shareWords', 'Share the words of a project.', { readOnlyHint: false }, input()),
});

// `remove_word` has no text and no marks of its own: the operation and its method give them.
const document = () => ({
  paths: {
    '/v1/projects/{id}/words': {
      get: { operationId: 'listWords', 'x-pinler-tool': { name: 'list_words', description: 'List the words of a project.', hints: { read_only: true } } },
      post: { operationId: 'addWord', 'x-pinler-tool': { name: 'add_word', description: 'Add a word. A person reads it first.',
        hints: { read_only: false, destructive: false, idempotent: true } } },
    },
    '/v1/projects/{id}/words/{word}': {
      parameters: [{ name: 'id', in: 'path', required: true }],
      delete: { operationId: 'removeWord', summary: ' Remove a word. ', 'x-pinler-tool': { name: 'remove_word' } },
    },
    '/v1/health': { get: { operationId: 'health', 'x-pinler-tool': { exempt: { reason: 'Service liveness for operators, outside any workspace.' } } } },
    '/v1/shelves': { get: { operationId: 'listShelves', 'x-pinler-tool': { name: 'list_shelves', description: 'List the shelves.' } } },
  },
});

function tree() {
  const entries = recorded();
  return {
    document: document(),
    names: { present: ['add_word', 'list_shelves', 'list_words', 'remove_word'], to_come: ['share_words'] },
    exemptions: { health: 'Service liveness for operators, outside any workspace.' },
    entries,
    before: { start: '5e1f00d5e1f00d5e1f00d5e1f00d5e1f00d5e1f0', toCome: ['remove_word', 'share_words'], entries: structuredClone(entries) },
  };
}

async function put(root, path, value) {
  const file = join(root, path);
  await mkdir(dirname(file), { recursive: true });
  await writeFile(file, JSON.stringify(value, null, 2) + '\n');
}

async function check(change = () => {}) {
  const planted = tree();
  change(planted);
  const root = await mkdtemp(join(tmpdir(), 'pinler-tool-contract-'));
  try {
    await put(root, 'contracts/openapi/pinler-api.v1.json', planted.document);
    await put(root, 'contracts/tools/names.json', planted.names);
    await put(root, 'contracts/tools/exemptions.json', planted.exemptions);
    for (const [name, value] of Object.entries(planted.entries)) await put(root, 'contracts/tools/schemas/' + name + '.json', value);
    const before = { ...planted.before, entries: new Map(Object.entries(planted.before.entries)) };
    return await checkToolContract({ root, before });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

const words = (planted) => planted.document.paths['/v1/projects/{id}/words'];
const shared = (planted) => planted.entries.share_words.inputSchema;

test('a tree in order passes, with what it counts', async () => {
  const { problems, notes, summary } = await check();
  assert.deepEqual(problems, []);
  assert.deepEqual(notes, []);
  assert.equal(summary, '5 operations, 4 tools, 1 exempt; 3 of 4 recorded tools are there, 1 to come; 0 differences of inputs explained;'
    + ' compared with 5e1f00d5e1f00d5e1f00d5e1f00d5e1f00d5e1f0');
});

// `share_words` is code alone: it has no operation, the document lists its note with its input apart.
const alone = (planted) => {
  planted.document['x-pinler-lone-tools'] = [{ name: 'share_words', description: 'Share the words of a project.', hints: { read_only: false },
    module: 'words', inputSchema: input() }];
  planted.entries.share_words.operationId = null;
  planted.before.entries.share_words.operationId = null;
  planted.names = { present: ['add_word', 'list_shelves', 'list_words', 'remove_word', 'share_words'], to_come: [] };
};

test('a tool of code alone is a tool of the document, with its text, marks and input', async () => {
  const { problems, summary } = await check(alone);
  assert.deepEqual(problems, []);
  assert.match(summary, /^5 operations, 5 tools, 1 exempt; 4 of 4 recorded tools are there, 0 to come;/);
  const told = await check((planted) => { alone(planted); planted.document['x-pinler-lone-tools'][0].description = 'Share words.'; });
  assert.deepEqual(told.problems, ['share_words tells agents "Share words.", the record "Share the words of a project."']);
  const narrowed = await check((planted) => { alone(planted); delete planted.document['x-pinler-lone-tools'][0].inputSchema.properties.kind; });
  assert.ok(narrowed.problems.some((problem) => problem.startsWith('share_words, input kind')), narrowed.problems.join('\n'));
});

test('the first inventory accepts only names backed by recordings', async () => {
  const first = (planted) => {
    planted.before.toCome = null;
    planted.before.entries = {};
  };
  assert.deepEqual((await check(first)).problems, []);
  const { problems } = await check((planted) => {
    first(planted);
    planted.names.to_come.push('unknown_tool');
  });
  assert.equal(problems.length, 1);
  assert.match(problems[0], /^unknown_tool was added/);
});

test('an existing empty inventory cannot grow again', async () => {
  const { problems } = await check((planted) => { planted.before.toCome = []; });
  assert.ok(problems.some((problem) => problem.startsWith('share_words was added')));
});

const refused = {
  // Every operation has a note or an exemption of the file.
  'an operation with neither a note nor an exemption': [(planted) => { delete planted.document.paths['/v1/health'].get['x-pinler-tool']; },
    /^GET \/v1\/health \(health\) has neither a tool note nor an exemption$/],
  'an exemption the file does not name': [(planted) => { planted.exemptions = {}; },
    /^GET \/v1\/health \(health\) is exempt, and contracts\/tools\/exemptions.json does not name it$/],
  'an exemption for another reason': [(planted) => { planted.exemptions.health = 'Operators read it.'; },
    /^GET \/v1\/health \(health\) is exempt for another reason than contracts\/tools\/exemptions.json gives: "Operators read it."$/],
  'a note without a name': [(planted) => { delete words(planted).get['x-pinler-tool'].name; }, /^GET \/v1\/projects\/\{id\}\/words \(listWords\) has a tool note without a name$/],
  // Every recorded name has a tool or is to come, and the list to come only shrinks.
  'a recorded tool that is neither there nor to come': [(planted) => { planted.names.to_come = []; },
    /^share_words is recorded, is no tool of the API document and is not in `to_come`$/],
  'a name added to the list to come': [(planted) => { planted.before.toCome = ['remove_word']; },
    /^share_words was added to `to_come` of contracts\/tools\/names.json, a list that only shrinks$/],
  'one name on two operations': [(planted) => { planted.document.paths['/v1/shelves'].get['x-pinler-tool'].name = 'list_words'; },
    /^list_words is the tool of two operations: GET \/v1\/projects\/\{id\}\/words \(listWords\) and GET \/v1\/shelves \(listShelves\)$/],
  // Name, text and marks are the recorded ones.
  'a renamed tool': [(planted) => { words(planted).get['x-pinler-tool'].name = 'list_all_words'; },
    /^GET \/v1\/projects\/\{id\}\/words \(listWords\) is the operation of list_words in the record, and its note does not name that tool$/],
  'a recorded operation made exempt': [(planted) => { words(planted).post['x-pinler-tool'] = { exempt: { reason: 'Words are added by people.' } };
    planted.exemptions.addWord = 'Words are added by people.'; },
  /^POST \/v1\/projects\/\{id\}\/words \(addWord\) is the operation of add_word in the record/],
  'a recorded tool on another operation': [(planted) => { words(planted).post.operationId = 'addWords'; },
    /^add_word is recorded on addWord, the document has it on addWords$/],
  'a description that differs by a space': [(planted) => { words(planted).get['x-pinler-tool'].description = 'List the words of a project. '; },
    /^list_words tells agents "List the words of a project. ", the record "List the words of a project."$/],
  'a description left to an operation that says another thing': [(planted) => { planted.document.paths['/v1/projects/{id}/words/{word}'].delete.summary = 'Removes a word.'; },
    /^remove_word tells agents "Removes a word.", the record "Remove a word."$/],
  'a mark that was absent': [(planted) => { words(planted).get['x-pinler-tool'].hints.idempotent = true; },
    /^list_words has the marks \{"readOnlyHint":true,"idempotentHint":true\}, the record \{"readOnlyHint":true\}$/],
  'a mark the method does not give': [(planted) => { planted.entries.remove_word.annotations.idempotentHint = true; planted.before.entries.remove_word.annotations.idempotentHint = true; },
    /^remove_word has the marks \{"readOnlyHint":false,"destructiveHint":true\}, the record \{"readOnlyHint":false,"destructiveHint":true,"idempotentHint":true\}$/],
  // A recorded entry changes only by additions.
  'an entry taken away': [(planted) => { delete planted.entries.share_words; }, /^contracts\/tools\/schemas\/share_words.json was taken away; a recorded tool stays$/],
  'an input taken away': [(planted) => { delete shared(planted).properties.kind; }, /^share_words, kind, name: "there" -> undefined takes away/],
  'a new required input': [(planted) => { shared(planted).required.push('limit'); }, /^share_words, \(input\), required: \["projectId"\] -> \["limit","projectId"\] takes away/],
  'an enum word taken away': [(planted) => { shared(planted).properties.kind.enum = ['page']; }, /^share_words, kind, enum: \["page","domain"\] -> \["page"\] takes away/],
  'a tighter bound': [(planted) => { shared(planted).properties.limit.maximum = 100; }, /^share_words, limit, maximum: 200 -> 100 takes away/],
  'a bound where there was none': [(planted) => { shared(planted).properties.kind.maxLength = 6; }, /^share_words, kind, maxLength: undefined -> 6 takes away/],
  'another type': [(planted) => { shared(planted).properties.limit.type = 'number'; }, /^share_words, limit, type: "integer" -> "number" takes away/],
  'a new pattern': [(planted) => { shared(planted).properties.kind.pattern = '^[a-z]+$'; }, /^share_words, kind, pattern: undefined -> "\^\[a-z\]\+\$" takes away/],
  'a new default': [(planted) => { shared(planted).properties.limit.default = 50; }, /^share_words, limit, default: undefined -> 50 takes away/],
  'unknown members refused': [(planted) => { shared(planted).additionalProperties = false; }, /^share_words, \(input\), additionalProperties: undefined -> false takes away/],
  'a shape taken away': [(planted) => { shared(planted).properties.either.anyOf.pop(); }, /^share_words, either, type: undefined -> "number" takes away/],
  'a new shape beside a changed one': [(planted) => { shared(planted).properties.either.anyOf = [{ type: 'number' }, { type: 'string', maxLength: 5 }, { type: 'boolean' }]; },
    /^share_words, either, shapes: 2 -> 3 takes away/],
  // Shapes where there were none narrow: each shape adds its rules to what stood there.
  'shapes where there were none, on the whole input': [(planted) => { shared(planted).anyOf = [{ required: ['limit'] }, { required: ['kind'] }]; },
    /^share_words, \(input\), shapes: 0 -> 2 takes away/],
  'shapes where there were none, on a typed member': [(planted) => { shared(planted).properties.limit.anyOf = [{ maximum: 10 }, { minimum: 100 }]; },
    /^share_words, limit, shapes: 0 -> 2 takes away/],
  // A member named `input` is that member, not the whole input.
  'a new shape beside a changed one, on a member named input': [(planted) => {
    shared(planted).properties.input.anyOf = [{ type: 'number' }, { type: 'string', maxLength: 5 }, { type: 'boolean' }];
  }, /^share_words, input, shapes: 2 -> 3 takes away/],
  'a changed mark': [(planted) => { planted.entries.share_words.annotations.destructiveHint = false; },
    /^share_words: `annotations` was \{"readOnlyHint":false\} and is \{"readOnlyHint":false,"destructiveHint":false\}$/],
  'another operation id': [(planted) => { planted.entries.share_words.operationId = 'shareAllWords'; }, /^share_words: `operationId` was "shareWords" and is "shareAllWords"$/],
  // A recorded tool takes what the record takes: the report of tools/tool-report.mjs finds nothing unexplained.
  'an input the operation offers and the record does not have': [(planted) => {
    words(planted).get.parameters = [{ name: 'limit', in: 'query', required: false, schema: { type: 'integer' } }];
  }, /^list_words, input limit, name: undefined in the record, "there" from the operation$/],
};

for (const [name, [change, expected]] of Object.entries(refused)) {
  test('refuses ' + name, async () => {
    const { problems } = await check(change);
    assert.ok(problems.some((problem) => expected.test(problem)), JSON.stringify(problems, null, 2));
  });
}

const additions = {
  'a new optional input': (planted) => { shared(planted).properties.note = { type: 'string' }; },
  'a required input made optional': (planted) => { shared(planted).required = []; },
  'a looser bound': (planted) => { shared(planted).properties.limit.maximum = 500; },
  'a bound taken away': (planted) => { delete shared(planted).properties.limit.minimum; },
  'a new enum word': (planted) => { shared(planted).properties.kind.enum.push('site'); },
  'a value that may be null': (planted) => { shared(planted).properties.kind = { anyOf: [shared(planted).properties.kind, { type: 'null' }] }; },
  'a new shape beside the old ones': (planted) => { shared(planted).properties.either.anyOf.push({ type: 'boolean' }); },
  'marks written in another order': (planted) => { planted.entries.add_word.annotations = { idempotentHint: true, destructiveHint: false, readOnlyHint: false }; },
};

for (const [name, change] of Object.entries(additions)) {
  test('takes ' + name, async () => assert.deepEqual((await check(change)).problems, []));
}

test('shows a new description and lets it pass', async () => {
  const { problems, notes } = await check((planted) => {
    planted.entries.share_words.description = 'Share the words of a project with a link.';
    shared(planted).properties.limit.description = 'At most this many.';
  });
  assert.deepEqual(problems, []);
  assert.deepEqual(notes, [
    'share_words tells agents something new: "Share the words of a project with a link.", before "Share the words of a project."',
    'share_words, limit, description: undefined -> "At most this many."',
  ]);
});
