// SPDX-License-Identifier: Apache-2.0
// The record of the old tool server against itself and against the API document of the old code.
import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { readCsv } from '../../../tools/csv.mjs';
import { brokenInputs, sample } from './samples.mjs';

const contracts = new URL('../../../contracts/', import.meta.url);
const golden = new URL('../../golden/tools/', import.meta.url);
const json = async (name, folder = contracts) => JSON.parse(await readFile(new URL(name, folder), 'utf8'));
const lines = async (name) => (await readFile(new URL(name, golden), 'utf8')).trim().split(/\r?\n/).map((line) => JSON.parse(line));

// `names.json` says which tools are there and which are to come, new ones too. An old one leaves it only with a reason in the ledger.
const { present, to_come: toCome } = await json('tools/names.json');
const ledger = await readCsv(fileURLToPath(new URL('../port/tools.csv', contracts)));
const listed = new Set([...present, ...toCome]);
const isKept = ({ tool, status }) => listed.has(tool) || ['replaced', 'not needed'].includes(status);
const names = ledger.filter(isKept).map(({ tool }) => tool).toSorted();
const entries = await Promise.all(names.map((name) => json('tools/schemas/' + name + '.json')));
const exemptions = await json('tools/exemptions.json');
const visibility = await json('tools/visibility.json');
const calls = await lines('requests.jsonl');

const operations = new Map();
for (const [path, methods] of Object.entries((await json('openapi/old.json')).paths)) {
  for (const [method, operation] of Object.entries(methods)) {
    if (operation.operationId) operations.set(operation.operationId, { method: method.toUpperCase(), path });
  }
}

test('243 tools, each with its own file', async () => {
  assert.equal(names.length, 243);
  assert.deepEqual(names, names.toSorted());
  const files = await readdir(new URL('tools/schemas/', contracts));
  assert.deepEqual(files.toSorted(), names.map((name) => name + '.json').toSorted());
  assert.deepEqual(entries.map(({ name }) => name), names);
});

test('the two kinds of limited keys see 37 and 41 tools', () => {
  assert.equal(visibility.read.length, 37);
  assert.equal(visibility.research.length, 41);
  for (const name of [...visibility.read, ...visibility.research]) assert.ok(names.includes(name), name);
  for (const name of visibility.read) assert.ok(visibility.research.includes(name), name);
});

test('every operation of the old API is a tool or has a reason not to be one', () => {
  const used = entries.map(({ operationId }) => operationId).filter(Boolean);
  assert.deepEqual(entries.filter(({ operationId }) => !operationId).map(({ name }) => name), ['connect_provider']);
  assert.equal(new Set(used).size, used.length);
  // The file goes on with the operations of the new server that are no tool.
  const exempt = Object.keys(exemptions).filter((operation) => operations.has(operation));
  assert.equal(exempt.length, 41);
  for (const reason of Object.values(exemptions)) assert.ok(reason.length >= 20, reason);
  assert.deepEqual([...used, ...exempt].toSorted(), [...operations.keys()].toSorted());
});

test('every tool was called with everything and with the least', () => {
  for (const name of names) {
    const ways = calls.filter(({ tool }) => tool === name).map(({ way }) => way);
    assert.ok(ways.includes('everything') && ways.includes('required'), name);
  }
});

// Every `{part}` of a path stands for one value without a slash.
function fits({ method, path }, operation) {
  const pattern = path.replaceAll(/[.+?()|]/g, '\\$&').replaceAll(/\{[^}]+\}/g, '[^/]+');
  const [asked] = operation.path.split('?');
  return method === operation.method && new RegExp('^' + pattern + '$').test(asked);
}

test('a call reaches the operation of its tool', () => {
  for (const { tool, way, requests } of calls) {
    const { operationId } = entries.find(({ name }) => name === tool);
    if (operationId) assert.ok(fits(operations.get(operationId), requests.at(-1)), tool + ', ' + way + ': ' + requests.at(-1).path);
    else assert.deepEqual(requests.map(({ method }) => method), ['GET']);
  }
});

test('no value in a path needs to be written differently', () => {
  for (const { tool, requests } of calls) {
    for (const { path } of requests) assert.match(path.split('?')[0], /^[A-Za-z0-9/_.-]+$/, tool);
  }
});

const schema = { type: 'object', required: ['name'], properties: {
  name: { type: 'string', minLength: 1, maxLength: 10 },
  code: { type: 'string', pattern: '^[A-Z]{2}$' },
  note: { anyOf: [{ type: 'string' }, { type: 'null' }] },
  rows: { type: 'array', minItems: 1, maxItems: 3, items: { type: 'object', additionalProperties: false, required: ['id'], properties: { id: { type: 'string', format: 'uuid' } } } },
} };

test('a sample uses everything, the least or nothing', () => {
  const everything = sample(schema, 'tool', { everything: true });
  assert.deepEqual(Object.keys(everything), ['name', 'code', 'note', 'rows']);
  assert.equal(everything.code, 'US');
  assert.equal(everything.rows.length, 2);
  assert.notEqual(everything.rows[0].id, everything.rows[1].id);
  assert.deepEqual(sample(schema, 'tool', { everything: true }), everything);
  assert.deepEqual(Object.keys(sample(schema, 'tool', {})), ['name']);
  assert.equal(sample(schema, 'tool', { everything: true, empty: true }).note, null);
});

test('a broken input breaks one rule', () => {
  const broken = brokenInputs(schema, sample(schema, 'tool', { everything: true }));
  const told = broken.map(({ rule, path }) => rule + ' ' + path.join('.'));
  for (const rule of ['required name', 'type name', 'minLength name', 'maxLength name', 'pattern code', 'minItems rows', 'maxItems rows', 'twice rows',
    'closed rows.0.not_known', 'required rows.0.id', 'format rows.0.id']) assert.ok(told.includes(rule), rule);
  assert.equal(broken.find(({ rule }) => rule === 'maxItems').input.rows.length, 4);
});
