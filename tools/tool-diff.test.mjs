// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { differences, wholeInput } from './tool-diff.mjs';

const folder = new URL('../contracts/tools/schemas/', import.meta.url);
const recorded = {
  $schema: 'http://json-schema.org/draft-07/schema#',
  type: 'object',
  properties: {
    name: { type: 'string', minLength: 1, maxLength: 160, description: 'What it is called.' },
    kind: { type: 'string', enum: ['page', 'domain'] },
    count: { type: 'integer', minimum: 1, maximum: 20, default: 5 },
    id: { type: 'string', format: 'uuid', pattern: '^[0-9a-f-]{36}$' },
    code: { type: 'string', pattern: '^[A-Z]{2}$' },
    note: { anyOf: [{ type: 'string', maxLength: 40 }, { type: 'null' }] },
    rows: { type: 'array', minItems: 1, maxItems: 5, items: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] } },
    values: { type: 'object', propertyNames: { type: 'string', maxLength: 96 }, additionalProperties: { type: 'number' } },
    either: { anyOf: [{ type: 'number' }, { type: 'object', properties: { from: { type: 'number' } } }] },
  },
  required: ['name', 'kind'],
};

function changed(change) {
  const copy = structuredClone(recorded);
  change(copy.properties, copy);
  return differences(recorded, copy);
}

const planted = {
  'a new name': [(own) => { own.more = { type: 'string' }; }, { path: 'more', rule: 'name', is: 'there' }],
  'a name that went': [(own) => { delete own.code; }, { path: 'code', rule: 'name', was: 'there' }],
  'another type': [(own) => { own.count.type = 'number'; }, { path: 'count', rule: 'type', was: 'integer', is: 'number' }],
  'a word less': [(own) => { own.kind.enum.pop(); }, { path: 'kind', rule: 'enum', was: ['page', 'domain'], is: ['page'] }],
  'another bound': [(own) => { own.count.maximum = 10; }, { path: 'count', rule: 'maximum', was: 20, is: 10 }],
  'another length': [(own) => { own.name.maxLength = 80; }, { path: 'name', rule: 'maxLength', was: 160, is: 80 }],
  'another pattern': [(own) => { own.code.pattern = '^[a-z]{2}$'; }, { path: 'code', rule: 'pattern', was: '^[A-Z]{2}$', is: '^[a-z]{2}$' }],
  'a format that went': [(own) => { own.id = { type: 'string' }; }, { path: 'id', rule: 'format', was: 'uuid' }],
  'another default': [(own) => { own.count.default = 6; }, { path: 'count', rule: 'default', was: 5, is: 6 }],
  'another description': [(own) => { own.name.description = 'Its name.'; }, { path: 'name', rule: 'description', was: 'What it is called.', is: 'Its name.' }],
  'one more required': [(own, all) => { all.required.push('count'); }, { path: wholeInput, rule: 'required', was: ['kind', 'name'], is: ['count', 'kind', 'name'] }],
  'closed to others': [(own, all) => { all.additionalProperties = false; }, { path: wholeInput, rule: 'additionalProperties', is: false }],
  'null no more': [(own) => { own.note = { type: 'string', maxLength: 40 }; }, { path: 'note', rule: 'nullable', was: true }],
  'a rule in a list': [(own) => { own.rows.items.required = []; }, { path: 'rows[]', rule: 'required', was: ['text'] }],
  'the size of a list': [(own) => { own.rows.maxItems = 4; }, { path: 'rows', rule: 'maxItems', was: 5, is: 4 }],
  'the values of free names': [(own) => { own.values.additionalProperties.type = 'integer'; }, { path: 'values.*', rule: 'type', was: 'number', is: 'integer' }],
  'the rule for free names': [(own) => { delete own.values.propertyNames.maxLength; }, { path: 'values', rule: 'propertyNames', was: { type: 'string', maxLength: 96 } }],
  'a shape less': [(own) => { own.either = { anyOf: [own.either.anyOf[0], { type: 'boolean' }, { type: 'string' }] }; }, { path: 'either', rule: 'shapes', was: 2, is: 3 }],
  'a member named input, apart from the whole input': [(own) => { own.input = { type: 'object' }; }, { path: 'input', rule: 'name', is: 'there' }],
  'a member whose name holds a sign of the paths': [(own) => { own['(input)'] = { type: 'object' }; }, { path: '"(input)"', rule: 'name', is: 'there' }],
  'a rule in a shape': [(own) => { own.either.anyOf[1].properties.from.type = 'integer'; }, { path: 'either(2).from', rule: 'type', was: 'number', is: 'integer' }],
};

for (const [name, [change, expected]] of Object.entries(planted)) {
  test('tells ' + name, () => assert.deepEqual(changed(change), [expected]));
}

test('two spellings of the same rules are no difference', () => {
  const other = {
    $schema: 'https://json-schema.org/draft/2020-12/schema',
    $defs: {
      Kind: { oneOf: [{ type: 'string', const: 'domain', description: 'A whole site.' }, { type: 'string', const: 'page' }] },
      Row: { title: 'Row', required: ['text'], type: 'object', properties: { text: { type: 'string' } }, additionalProperties: true },
    },
    required: ['kind', 'name'],
    type: 'object',
    properties: {
      rows: { type: 'array', minItems: 1, maxItems: 5, items: { $ref: '#/$defs/Row' } },
      note: { type: ['string', 'null'], maxLength: 40 },
      kind: { $ref: '#/$defs/Kind' },
      count: { type: 'integer', format: 'uint8', exclusiveMinimum: 0, maximum: 20, default: 5 },
      name: { type: 'string', minLength: 1, maxLength: 160, description: 'What it is called.' },
      id: { type: 'string', format: 'uuid' },
      code: { type: 'string', minLength: 0, pattern: '^[A-Z]{2}$' },
      values: { type: 'object', propertyNames: { type: 'string', maxLength: 96 }, additionalProperties: { type: 'number', format: 'double' } },
      either: { oneOf: [{ type: 'number' }, { type: 'object', properties: { from: { type: 'number' } } }] },
    },
  };
  assert.deepEqual(differences(recorded, other), []);
});

test('a word the API document keeps for itself is no rule', () => {
  const left = { type: 'object', properties: { name: { type: 'string', maxLength: 160 } } };
  const right = { type: 'object', properties: { name: { type: 'string', maxLength: 160, 'x-trim': true } } };
  assert.deepEqual(differences(left, right), []);
});

test('a reference or nothing is the same as the type or nothing', () => {
  const left = { type: 'object', properties: { day: { anyOf: [{ type: 'string', enum: ['one', 'two'] }, { type: 'null' }] } } };
  const right = { type: 'object', $defs: { Day: { enum: ['two', 'one'] } }, properties: { day: { anyOf: [{ $ref: '#/$defs/Day' }, { type: 'null' }] } } };
  assert.deepEqual(differences(left, right), []);
});

test('a whole number keeps the bound of its size', () => {
  const left = { type: 'object', properties: { offset: { type: 'integer', minimum: 0, maximum: 2147483647 } } };
  const right = (format) => ({ type: 'object', properties: { offset: { type: 'integer', minimum: 0, format } } });
  assert.deepEqual(differences(left, right('int32')), []);
  assert.deepEqual(differences(left, right('int64')), [{ path: 'offset', rule: 'maximum', was: 2147483647 }]);
});

test('every recorded tool equals itself', async () => {
  for (const file of await readdir(folder)) {
    const { inputSchema } = JSON.parse(await readFile(new URL(file, folder), 'utf8'));
    assert.deepEqual(differences(inputSchema, structuredClone(inputSchema)), [], file);
  }
});
