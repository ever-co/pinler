// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { checkRecorded } from './check-recorded.mjs';
import { differences } from './schema-check.mjs';

const json = (schema) => ({ content: { 'application/json': { schema } } });
const rule = {
  type: 'object',
  required: ['id', 'name'],
  properties: { id: { type: 'string', format: 'uuid' }, name: { type: 'string', maxLength: 20 }, readAt: { type: ['string', 'null'], format: 'date-time' } },
};

// The names of the parameters differ from the ledger on purpose: an address is the same whatever they are called.
const newDocument = () => ({
  paths: {
    '/v1/projects/{project_id}/rules': {
      parameters: [{ name: 'project_id', in: 'path', required: true, schema: { type: 'string', format: 'uuid' } }],
      get: {
        parameters: [{ name: 'limit', in: 'query', schema: { type: 'integer', maximum: 100 } }],
        responses: { 200: json({ type: 'object', required: ['items'], properties: { items: { type: 'array', items: { $ref: '#/components/schemas/Rule' } } } }) },
      },
      post: {
        requestBody: { required: true, ...json({ type: 'object', required: ['name'], properties: { name: { type: 'string' } } }) },
        responses: { 201: json({ $ref: '#/components/schemas/Rule' }), 400: { $ref: '#/components/responses/Invalid' } },
      },
    },
  },
  components: {
    schemas: { Rule: structuredClone(rule) },
    responses: { Invalid: json({ type: 'object', required: ['message'], properties: { message: { type: 'string' }, statusCode: { type: 'integer' } } }) },
  },
});

const address = '/v1/projects/<id:1>/rules';
const type = { 'content-type': 'application/json; charset=utf-8' };
const example = (request, status, body) => ({ test: 'rules work', server: 1, request: { path: address, headers: type, ...request },
  answer: { status, headers: type, ...(body && { body: { json: body } }) } });
const list = example({ method: 'GET', query: 'limit=20' }, 200, { items: [{ id: '<id:2>', name: 'Lost links', readAt: '<time:1>' }] });
const added = example({ method: 'POST', body: { json: { name: 'Lost links' } } }, 201, { id: '<id:2>', name: 'Lost links' });
const refusedRule = example({ method: 'POST', body: { json: { wrong: true } } }, 400, { message: 'Name the rule', statusCode: 400 });

const getRules = 'GET /v1/projects/{id}/rules';
const postRules = 'POST /v1/projects/{id}/rules';
const ledger = { [getRules]: 'ported', [postRules]: 'ported' };

async function check({ document = newDocument(), statuses = ledger, examples = [list, added, refusedRule], changes = [] } = {}) {
  const root = await mkdtemp(join(tmpdir(), 'pinler-recorded-'));
  const put = async (path, text) => {
    await mkdir(join(root, path, '..'), { recursive: true });
    await writeFile(join(root, path), text);
  };
  const rows = Object.entries(statuses).map(([name, status]) => name.replace(' ', ',') + ',026,' + status);
  try {
    await put('port/operations.csv', ['method,path,owner,status', ...rows, ''].join('\n'));
    await put('port/api-changes.csv', ['operation,difference,why', ...changes.map((cells) => cells.join(',')), ''].join('\n'));
    await put('tests/golden/api/rules.jsonl', examples.map((line) => JSON.stringify(line)).join('\n') + '\n');
    if (document) await put('contracts/openapi/pinler-api.v1.json', JSON.stringify(document));
    const { problems, open } = await checkRecorded({ root });
    return { problems, open: open.map(({ line }) => line) };
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

const only = (text) => text + ' (1 example, the first in rules.jsonl, "rules work")';
const changed = (change) => {
  const document = newDocument();
  change(document.paths['/v1/projects/{project_id}/rules'], document.components.schemas.Rule);
  return document;
};

test('a document that describes everything passes', async () => {
  assert.deepEqual(await check(), { problems: [], open: [] });
});

test('a member removed from the document is named with its operation', async () => {
  const document = changed((_, schema) => delete schema.properties.readAt);
  assert.deepEqual((await check({ document })).problems, [only(getRules + ': answer 200 /items/*/readAt is not in the document')]);
});

test('each thing the document forgets or narrows is named', async () => {
  const cases = [
    [({ get }) => get.parameters.pop(), getRules + ': request query limit is not in the document'],
    [({ get }) => (get.parameters[0].schema.maximum = 10), getRules + ': request query limit 20 is outside the range'],
    [({ get }) => (get.parameters[0].required = true, get.parameters[0].name = 'page'), getRules + ': request query limit is not in the document'],
    [({ post }) => delete post.requestBody, postRules + ': request body is not in the document'],
    [({ post }) => post.requestBody.content['application/json'].schema.required.push('kind'), postRules + ': request /kind is missing in the recording'],
    [({ post }) => delete post.responses[400], postRules + ': answer 400 is not in the document'],
    [({ post }) => delete post.responses[201].content, postRules + ': answer 201 body is not in the document'],
    [({ get }) => (get.responses[200].content = { 'text/csv': {} }), getRules + ': answer 200 body as application/json is not in the document'],
  ];
  for (const [change, expected] of cases) {
    const { problems } = await check({ document: changed(change) });
    assert.ok(problems.includes(only(expected)), expected + '\n' + problems.join('\n'));
  }
});

test('an operation that is open may be missing or differ, and is shown', async () => {
  const statuses = { [getRules]: 'open', [postRules]: 'open' };
  const missing = await check({ statuses, document: null });
  assert.deepEqual(missing, { problems: [], open: [getRules + ': is not in the document (1 example)', postRules + ': is not in the document (2 examples)'] });
  const document = changed((_, schema) => delete schema.properties.readAt);
  const different = await check({ statuses, document });
  assert.deepEqual([different.problems.length, different.open.length], [0, 1]);
});

test('an operation that is ported and missing fails', async () => {
  const document = changed((item) => delete item.get);
  assert.deepEqual((await check({ document })).problems, [getRules + ': is not in the document (1 example)']);
});

test('an operation that is not needed, or replaced by another address, is left out', async () => {
  const document = changed((item) => delete item.get);
  for (const status of ['not needed', 'replaced']) {
    assert.deepEqual((await check({ document, statuses: { ...ledger, [getRules]: status } })).problems, []);
  }
});

test('a wanted difference needs a sentence and has to exist', async () => {
  const document = changed((_, schema) => delete schema.properties.readAt);
  const text = 'answer 200 /items/*/readAt is not in the document';
  assert.deepEqual((await check({ document, changes: [[getRules, text, 'The list never showed it.']] })).problems, []);
  assert.match((await check({ document, changes: [[getRules, text, '']] })).problems[0], /says nowhere why/);
  assert.match((await check({ changes: [[getRules, text, 'The list never showed it.']] })).problems[0], /does not have .* any more/);
  assert.match((await check({ changes: [['GET /v1/rules', text, 'The list never showed it.']] })).problems[0], /no operation is called/);
});

test('a recorded request without a row in the ledger fails, unless the old app has no such address', async () => {
  const strange = { ...list, request: { ...list.request, path: '/v1/unheard' } };
  assert.deepEqual((await check({ examples: [strange] })).problems, ['port/operations.csv has no row for GET /v1/unheard in rules.jsonl']);
  const refused = { ...strange, answer: { status: 404, headers: type, body: { json: { message: 'Cannot GET /v1/unheard' } } } };
  assert.deepEqual((await check({ examples: [refused] })).problems, []);
});

const compared = (value, schema) => differences(value, schema, newDocument()).map(({ path, text }) => path + ' ' + text);

test('values are compared with what the schema says about them', () => {
  assert.deepEqual(compared('x', { type: 'integer' }), ['/ "x" is no integer']);
  assert.deepEqual(compared(1.5, { type: 'integer' }), ['/ 1.5 is no integer']);
  assert.deepEqual(compared(2 ** 40, { type: 'integer', format: 'int32' }), ['/ 1099511627776 is outside the range']);
  assert.deepEqual(compared('c', { enum: ['a', 'b'] }), ['/ "c" is not one of the listed values']);
  assert.deepEqual(compared('today', { type: 'string', format: 'date' }), ['/ "today" is no date']);
  assert.deepEqual(compared([1, 1], { type: 'array', uniqueItems: true }), ['/ has an entry twice']);
  assert.deepEqual(compared({ a: 'x' }, { type: 'object', additionalProperties: { type: 'integer' } }), ['/* "x" is no integer']);
  assert.deepEqual(compared({ any: 1 }, {}), []);
  assert.deepEqual(compared({ any: 1 }, { type: 'object' }), ['/any is not in the document']);
});

test('what stands for a value is compared as far as it is known', () => {
  assert.deepEqual(compared('<id:1>', { type: 'string', format: 'uuid' }), []);
  assert.deepEqual(compared('<time:1>', { type: 'string', format: 'uuid' }), ['/ "<time>" is no uuid']);
  assert.deepEqual(compared('<day:-3>', { type: 'string', format: 'date' }), []);
  assert.deepEqual(compared('<epoch:1>', { type: 'integer' }), []);
  assert.deepEqual(compared('<token:1>', { type: 'string', maxLength: 3 }), []);
  assert.deepEqual(compared('ghp_<36 times a>', { type: 'string', pattern: '^ghp_[a-z]{36}$' }), []);
});

test('the parts of a composed schema are counted together, and of several forms the nearest', () => {
  const composed = { allOf: [{ $ref: '#/components/schemas/Rule' }, { type: 'object', properties: { count: { type: 'integer' } } }] };
  const value = { id: '<id:1>', name: 'a', count: 1 };
  assert.deepEqual(compared(value, composed), []);
  assert.deepEqual(compared({ ...value, more: 1 }, composed), ['/more is not in the document']);
  const forms = { oneOf: [{ type: 'null' }, { $ref: '#/components/schemas/Rule' }, { type: 'object', properties: { text: { type: 'string' } } }] };
  assert.deepEqual(compared(null, forms), []);
  assert.deepEqual(compared({ id: '<id:1>', name: 'a', more: 1 }, forms), ['/more is not in the document']);
});

test('a word of a schema this check does not know stops it', () => {
  assert.throws(() => compared({}, { unevaluatedProperties: false }), /does not understand "unevaluatedProperties"/);
});
