// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { compareDocuments } from './openapi-diff.mjs';

const json = (schema) => ({ content: { 'application/json': { schema } } });
const listed = { type: 'object', required: ['id', 'state'], properties: {
  id: { type: 'string', format: 'uuid' },
  state: { type: 'string', enum: ['open', 'done'] },
  note: { oneOf: [{ $ref: '#/components/schemas/Note' }, { type: 'null' }] },
} };
const note = { type: 'object', required: ['text'], properties: { text: { type: 'string', maxLength: 200 } } };
const asked = { type: 'object', required: ['name'], additionalProperties: false, properties: {
  name: { type: 'string', minLength: 1, maxLength: 80 }, days: { type: 'integer', minimum: 1, default: 7 },
} };
const refusal = { type: 'object', required: ['message'], properties: { statusCode: { type: 'integer' }, message: { type: 'string' } } };

const oldDocument = () => structuredClone({
  security: [{ tenantBearer: [] }],
  paths: { '/v1/rules/{id}': {
    parameters: [{ name: 'id', in: 'path', required: true, schema: { type: 'string', format: 'uuid' } }],
    get: {
      operationId: 'readRule',
      parameters: [{ name: 'limit', in: 'query', schema: { type: 'integer', maximum: 100, default: 20 } }],
      responses: { 200: { ...json(listed), headers: { 'Retry-After': {} } }, 404: json(refusal) },
    },
    put: {
      operationId: 'changeRule',
      requestBody: { required: true, ...json(asked) },
      responses: { 200: json(listed), 409: json({ ...refusal, properties: { ...refusal.properties, owner: { type: 'string' } } }) },
    },
  } },
  components: { schemas: { Note: note } },
});

// The same API as it comes out of types: other names, null among the types, one answer for every refusal.
const newDocument = () => {
  const ways = [{ tenantBearer: [] }, { browserCookie: [] }];
  const problem = { $ref: '#/components/responses/Problem' };
  const rule = structuredClone(listed);
  rule.properties.state = { $ref: '#/components/schemas/State' };
  rule.properties.note = { anyOf: [{ type: 'null' }, { $ref: '#/components/schemas/Note' }] };
  rule.properties.added = { type: 'string' };
  const change = structuredClone(asked);
  change.properties.days.format = 'int32';
  const id = { name: 'rule_id', in: 'path', required: true, schema: { type: 'string', format: 'uuid' } };
  return structuredClone({
    paths: { '/v1/rules/{rule_id}': {
      get: {
        operationId: 'readRule', security: ways,
        parameters: [id, { name: 'limit', in: 'query', required: false, schema: { type: 'integer', format: 'int64', maximum: 100, default: 20 } }],
        responses: { 200: { ...json({ $ref: '#/components/schemas/Rule' }), headers: { 'retry-after': {} } }, default: problem },
      },
      put: {
        operationId: 'changeRule', security: ways, parameters: [id],
        requestBody: { required: true, ...json({ $ref: '#/components/schemas/ChangeRule' }) },
        responses: { 200: json({ $ref: '#/components/schemas/Rule' }), default: problem,
          409: { content: { 'application/problem+json': { schema: { type: 'object', properties: { message: { type: 'string' }, owner: { type: 'string' } } } } } } },
      },
    } },
    components: {
      schemas: { Note: note, Rule: rule, State: { type: 'string', enum: ['open', 'done'] }, ChangeRule: change },
      responses: { Problem: { content: { 'application/problem+json': { schema: { type: 'object', properties: { message: { type: 'string' } } } } } } },
    },
  });
};

const [getRule, putRule] = ['GET /v1/rules/{id}', 'PUT /v1/rules/{id}'];

async function compare({ change = () => {}, old = oldDocument(), status = 'ported', changes = [], isWritten = true } = {}) {
  const root = await mkdtemp(join(tmpdir(), 'pinler-openapi-'));
  const document = newDocument();
  change(document);
  const rows = [getRule, putRule].map((name) => [...name.split(' '), '026', status].join(','));
  const files = {
    'port/operations.csv': ['method,path,owner,status', ...rows, ''],
    'contracts/openapi/old.json': [JSON.stringify(old)],
    'contracts/openapi/pinler-api.v1.json': [JSON.stringify(document)],
    'contracts/openapi/changes.csv': ['operation,difference,why', ...changes.map((cells) => cells.join(',')), ''],
  };
  if (!isWritten) delete files['contracts/openapi/pinler-api.v1.json'];
  try {
    for (const [path, lines] of Object.entries(files)) {
      await mkdir(join(root, path, '..'), { recursive: true });
      await writeFile(join(root, path), lines.join('\n'));
    }
    return await compareDocuments({ root });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

const address = '/v1/rules/{rule_id}';
const schemas = (document) => document.components.schemas;
const query = (document) => document.paths[address].get.parameters[1];
const days = (document) => schemas(document).ChangeRule.properties.days;

test('the same API written in another way has no difference', async () => {
  assert.deepEqual(await compare(), { problems: [], open: [] });
});

const planted = {
  'an operation that is gone': [(document) => delete document.paths[address].get, getRule + ': is not in the document'],
  'another name of an operation': [(document) => (document.paths[address].get.operationId = 'getRule'), getRule + ': is called getRule instead of readRule'],
  'a key that is not taken': [(document) => document.paths[address].get.security.shift(), getRule + ': does not take tenantBearer'],
  'an operation open to everybody': [(document) => document.paths[address].get.security.push({}), getRule + ': can be called without a credential'],
  'a parameter that is gone': [(document) => document.paths[address].get.parameters.pop(), getRule + ': query limit is missing'],
  'a parameter that is needed now': [(document) => (query(document).required = true), getRule + ': query limit is required now'],
  'another default': [(document) => (query(document).schema.default = 50), getRule + ': query limit / has the default 50 instead of 20'],
  'a limit that is gone': [(document) => delete query(document).schema.maximum, getRule + ': query limit / has no maximum, it was 100'],
  'a limit of a request that is new': [(document) => (days(document).maximum = 30), putRule + ': body /days has the new maximum 30'],
  'a field of a request that is gone': [(document) => delete schemas(document).ChangeRule.properties.days, putRule + ': body /days is missing'],
  'a field of a request that is needed now': [(document) => schemas(document).ChangeRule.required.push('days'), putRule + ': body /days is required now'],
  'a new field that is needed': [(document) => Object.assign(schemas(document).ChangeRule.properties, { kind: { type: 'string' } }) && schemas(document).ChangeRule.required.push('kind'),
    putRule + ': body /kind is new and required'],
  'unknown members that are taken': [(document) => delete schemas(document).ChangeRule.additionalProperties, putRule + ': body / takes members it does not know'],
  'a body that can be left out': [(document) => delete document.paths[address].put.requestBody.required, putRule + ': body can be left out now'],
  'a listed value that is gone': [(document) => schemas(document).State.enum.pop(), getRule + ': answer 200 /state does not know the value "done"'],
  'a listed value that is new': [(document) => schemas(document).State.enum.push('late'), getRule + ': answer 200 /state has the new value "late"'],
  'a field of an answer that is gone': [(document) => delete schemas(document).Rule.properties.note, getRule + ': answer 200 /note is missing'],
  'a field of an answer that can be missing': [(document) => schemas(document).Rule.required.shift(), getRule + ': answer 200 /id is not always there any more'],
  'a field that cannot be null': [(document) => schemas(document).Rule.properties.note.anyOf.shift(), getRule + ': answer 200 /note is object instead of null or object'],
  'a limit inside a named part': [(document) => delete schemas(document).Note.properties.text.maxLength, getRule + ': answer 200 /note/text has no maxLength, it was 200'],
  'another type': [(document) => (schemas(document).Note.properties.text = { type: 'integer', maxLength: 200 }), getRule + ': answer 200 /note/text is integer instead of string'],
  'an answer that is gone': [(document) => delete document.paths[address].put.responses[200], putRule + ': answer 200 is missing'],
  'a header that is gone': [(document) => delete document.paths[address].get.responses[200].headers, getRule + ': answer 200 header Retry-After is missing'],
  'what one refusal says beyond the others': [(document) => delete document.paths[address].put.responses[409], putRule + ': answer 409 /owner is missing'],
};

for (const [name, [change, expected]] of Object.entries(planted)) {
  test('finds ' + name, async () => {
    const { problems } = await compare({ change });
    assert.ok(problems.includes(expected), 'wanted "' + expected + '", found ' + JSON.stringify(problems, null, 1));
  });
}

test('before the first operation there is no document, and a ported operation is missing', async () => {
  const gone = [getRule, putRule].map((name) => name + ': is not in the document');
  assert.deepEqual((await compare({ isWritten: false })).problems, gone);
  assert.deepEqual((await compare({ isWritten: false, status: 'open' })).problems, []);
});

test('an open operation fails nothing and its part is named', async () => {
  const { problems, open } = await compare({ change: planted['another default'][0], status: 'open' });
  assert.deepEqual(problems, []);
  assert.deepEqual(open, [{ owner: '026', line: planted['another default'][1] }]);
});

test('a wanted difference needs a sentence and has to exist', async () => {
  const [change, line] = planted['another default'];
  const difference = line.slice(getRule.length + 2);
  assert.deepEqual((await compare({ change, changes: [[getRule, difference, 'Fifty fit on a page now']] })).problems, []);
  const [unexplained] = (await compare({ change, changes: [[getRule, difference, 'better']] })).problems;
  assert.match(unexplained, /says nowhere why/);
  const [outdated] = (await compare({ changes: [[getRule, difference, 'Fifty fit on a page now']] })).problems;
  assert.match(outdated, /does not have .* any more/);
});

test('a schema that holds itself ends', async () => {
  const old = oldDocument();
  old.components.schemas.Note.properties.below = { $ref: '#/components/schemas/Note' };
  const { problems } = await compare({ old });
  assert.ok(problems.includes(getRule + ': answer 200 /note/below is missing'), JSON.stringify(problems));
});
