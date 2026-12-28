// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { countOperations, textsWithoutExample } from './coverage.mjs';

const example = (method, path, status, json = {}) => ({ request: { method, path }, answer: { status, body: { json } } });

test('counts examples per operation, and a fixed path wins over one with a value', () => {
  const operations = [{ method: 'GET', path: '/v1/lists/{id}', operation: 'getList' }, { method: 'GET', path: '/v1/lists/export', operation: 'exportLists' },
    { method: 'POST', path: '/v1/lists', operation: 'createList' }];
  const examples = [example('GET', '/v1/lists/<id:1>', 200), example('GET', '/v1/lists/<id:2>', 404), example('GET', '/v1/lists/export', 200),
    example('GET', '/v1/lists/a/b', 404)];
  const { counts, withoutExample, outsideTheOperations } = countOperations(examples, operations);
  assert.deepEqual(counts.getList, { examples: 2, statuses: { 200: 1, 404: 1 } });
  assert.equal(counts.exportLists.examples, 1);
  assert.deepEqual(withoutExample, [{ operation: 'createList', method: 'POST', path: '/v1/lists' }]);
  assert.deepEqual(outsideTheOperations, ['GET /v1/lists/a/b 404']);
});

test('lists the texts of the server no answer holds, with a value in the text standing for anything', () => {
  const row = (text, place = 'server') => ({ place, text, file: 'a.ts', line: '3', owner: '030' });
  const texts = [row('Send at most {…} mails a day.'), row('This list is closed.'), row('Nothing here.', 'web')];
  const answers = [example('POST', '/v1/mails', 400, { message: ['Send at most 20 mails a day.'] })];
  assert.deepEqual(textsWithoutExample(answers, texts), { '030': { 'a.ts': ['3: This list is closed.'] } });
});
