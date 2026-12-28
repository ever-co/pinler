// SPDX-License-Identifier: Apache-2.0
// The error answers of the writing model that no old test holds (T518): 400, 403, 404, 429, 500, a timeout and no
// connection. A local server answers as the old writer test's server does, with made-up error bodies; the old writer
// reads each under `record-hooks.mjs` and the recorded result is its sentence.
import test, { after, before } from 'node:test';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const old = (path) => import(pathToFileURL(join(process.env.G22_OLD_CODE, path)).href);
const { runWriter } = await old('packages/providers/dist/index.js');

const errors = {
  400: 'invalid_request_error',
  403: 'permission_error',
  404: 'not_found_error',
  429: 'rate_limit_error',
  500: 'api_error',
};
let answer = { status: 400 };

const server = createServer((request, response) => {
  request.resume();
  request.on('end', () => {
    if (answer.delayMs) {
      setTimeout(() => response.destroy(), answer.delayMs);
      return;
    }
    // The client waits as long as the answer asks before it tries again.
    response.writeHead(answer.status, { 'content-type': 'application/json', 'retry-after-ms': '1' });
    response.end(JSON.stringify({ type: 'error', error: { type: errors[answer.status], message: 'made-up ' + errors[answer.status] } }));
  });
});

let address;
before(async () => {
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  address = 'http://127.0.0.1:' + server.address().port;
});
after(() => server.close());

const schema = { type: 'object', properties: { title: { type: 'string' } }, required: ['title'], additionalProperties: false };
const request = (signal) => ({ maxTokens: 4000, schema, signal, messages: [{ role: 'user', content: 'Write the article.' }] });
const context = { credentials: { apiKey: 'made-up-model-key' } };

for (const status of [400, 403, 404, 429, 500]) {
  test('the model answers HTTP ' + status, async () => {
    process.env.ANTHROPIC_BASE_URL = address;
    answer = { status };
    await runWriter('claude', request(), context).catch(() => undefined);
  });
}

test('the model takes longer than the request may wait', async () => {
  process.env.ANTHROPIC_BASE_URL = address;
  answer = { delayMs: 2000 };
  await runWriter('claude', request(AbortSignal.timeout(200)), context).catch(() => undefined);
});

test('the model cannot be reached', async () => {
  process.env.ANTHROPIC_BASE_URL = 'http://127.0.0.1:9';
  await runWriter('claude', request(), context).catch(() => undefined);
});
