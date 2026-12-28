// SPDX-License-Identifier: Apache-2.0
import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
import { type ApiDocument, operationsOf } from './document.ts';
import { generateClient } from './generate.ts';

const settings = { source: 'words.json', operationModule: '../operation.ts' };

function readExample(): ApiDocument {
  const address = new URL('../../api-client/src/example/document.json', import.meta.url);
  return JSON.parse(readFileSync(address, 'utf8'));
}

function documentWith(operation: object): ApiDocument {
  return { openapi: '3.1.0', info: { title: 'Words', version: '1' }, paths: { '/v1/words': { get: operation } } };
}

test('every JSON operation of the API becomes a call, with what it does about repeated requests', () => {
  const calls = operationsOf(readExample()).filter(({ isFile }) => !isFile);
  const operations = calls.map(({ id, method, requestKey }) => [id, method, requestKey]);
  expect(operations).toEqual([
    ['addWord', 'POST', 'optional'],
    ['listWords', 'GET', 'none'],
    ['orderPrint', 'POST', 'required'],
    ['readWord', 'GET', 'none'],
    ['removeWord', 'DELETE', 'none'],
  ]);
});

test('an answer that is described once for many operations is read too', () => {
  const document = documentWith({ operationId: 'readPage', responses: { 200: { $ref: '#/components/responses/Page' } } });
  document.components = { responses: { Page: { content: { 'text/html': {} } } } };
  expect(operationsOf(document).map(({ isFile }) => isFile)).toEqual([true]);
  document.components = { responses: { Page: { content: { 'application/json': {} } } } };
  expect(operationsOf(document).map(({ isFile }) => isFile)).toEqual([false]);
});

test('a page or a file is opened by its address, so the client gives that in place of a call', async () => {
  const answer = { responses: { 200: { content: { 'text/csv': {} } } } };
  const document = documentWith({ operationId: 'getWordsFile', summary: 'Download the words', ...answer });
  document.paths['/v1/words']!.post = { operationId: 'printWords', ...answer };
  const { 'calls.ts': calls } = await generateClient(document, settings);
  expect(calls).toContain("import { file, operation } from '../operation.ts';");
  expect(calls).toContain(
    "/** Download the words */\nexport const getWordsFile = /* @__PURE__ */ file<operations['getWordsFile']>('/v1/words');\n",
  );
  expect(calls).not.toContain('printWords');
});

test('an operation marked closed to a browser gets no call; one without the mark keeps its call', () => {
  const answer = { responses: { 204: {} } };
  const policy = (access?: object) => ({ 'x-pinler-policy': { access } });
  const document = documentWith({ operationId: 'listWords', ...answer, ...policy({ browser: true }) });
  document.paths['/v1/words'] = {
    get: { operationId: 'listWords', ...answer, ...policy({ browser: true }) },
    post: { operationId: 'addWord', ...answer, ...policy({ browser: false }) },
    put: { operationId: 'replaceWords', ...answer, ...policy({ audience: 'members' }) },
    patch: { operationId: 'renameWord', ...answer, ...policy() },
    delete: { operationId: 'removeWord', ...answer },
  };
  const names = operationsOf(document).map(({ id }) => id);
  expect(names).toEqual(['listWords', 'removeWord', 'renameWord', 'replaceWords']);
});

test('the client of the API offers a page no operation that is closed to a browser', () => {
  const document = JSON.parse(readFileSync(new URL('../../../../contracts/openapi/pinler-api.v1.json', import.meta.url), 'utf8'));
  const calls = readFileSync(new URL('../../api-client/src/generated/calls.ts', import.meta.url), 'utf8');
  const closed: string[] = [];
  for (const item of Object.values<Record<string, { operationId?: string; 'x-pinler-policy'?: { access?: { browser?: boolean } } }>>(document.paths)) {
    for (const operation of Object.values(item)) {
      const isClosed = operation['x-pinler-policy']?.access?.browser === false;
      if (isClosed && operation.operationId) closed.push(operation.operationId);
    }
  }
  expect(closed.length).toBeGreaterThan(0);
  const offered = closed.filter((id) => calls.includes(`export const ${id} `));
  expect(offered).toEqual([]);
});

test('a description cannot leave its comment', async () => {
  const operation = { operationId: 'listWords', summary: 'Lists */ stop(); /* words.', responses: { 204: {} } };
  const files = await generateClient(documentWith(operation), settings);
  expect(files['calls.ts']).toContain('/** Lists * / stop(); /* words. */\nexport const listWords');
});

test('an operation without a usable name stops the generator', async () => {
  const responses = { 204: {} };
  await expect(generateClient(documentWith({ responses }), settings)).rejects.toThrow('GET /v1/words has no operation id.');
  const nameless = documentWith({ operationId: 'list words', responses });
  await expect(generateClient(nameless, settings)).rejects.toThrow('"list words" cannot be the name of an export.');
});

test('a field with a default may be left out', async () => {
  const document = documentWith({ operationId: 'listWords', responses: { 204: {} } });
  const language = { type: 'string', default: 'en' };
  document.components = { schemas: { AddWord: { type: 'object', properties: { language } } } };
  const files = await generateClient(document, settings);
  expect(files['schema.ts']).toContain('language?: string;');
});
