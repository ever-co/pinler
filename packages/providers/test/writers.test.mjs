import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { after, before, test } from 'node:test';
import { defaultClaudeModel, describeWriter, listWriters, registerWriter, runWriter } from '../dist/index.js';

const received = [];
let reply = () => ({ status: 200, stopReason: 'end_turn', text: '{"title":"Done"}' });

function event(name, data) {
  return 'event: ' + name + '\ndata: ' + JSON.stringify(data) + '\n\n';
}

function stream({ stopReason, text }) {
  const message = { id: 'msg_1', type: 'message', role: 'assistant', model: 'claude-test', content: [],
    stop_reason: null, stop_sequence: null, usage: { input_tokens: 12, output_tokens: 1 } };
  return event('message_start', { type: 'message_start', message })
    + event('content_block_start', { type: 'content_block_start', index: 0, content_block: { type: 'text', text: '' } })
    + event('content_block_delta', { type: 'content_block_delta', index: 0, delta: { type: 'text_delta', text } })
    + event('content_block_stop', { type: 'content_block_stop', index: 0 })
    + event('message_delta', { type: 'message_delta', delta: { stop_reason: stopReason, stop_sequence: null },
      usage: { output_tokens: 34 } })
    + event('message_stop', { type: 'message_stop' });
}

const server = createServer((request, response) => {
  let body = '';
  request.on('data', chunk => { body += chunk; });
  request.on('end', () => {
    received.push({ path: request.url, authorization: request.headers.authorization, body: JSON.parse(body) });
    const answer = reply();
    if (answer.status !== 200) {
      response.writeHead(answer.status, { 'content-type': 'application/json' });
      response.end(JSON.stringify({ type: 'error', error: { type: 'authentication_error', message: 'invalid x-api-key' } }));
      return;
    }
    response.writeHead(200, { 'content-type': 'text/event-stream' });
    response.end(stream(answer));
  });
});

before(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  process.env.ANTHROPIC_BASE_URL = 'http://127.0.0.1:' + server.address().port;
});
after(() => {
  delete process.env.ANTHROPIC_BASE_URL;
  server.close();
});

const schema = { type: 'object', properties: { title: { type: 'string' } }, required: ['title'], additionalProperties: false };
const request = { maxTokens: 4000, schema, messages: [{ role: 'system', content: 'Write for Example.' },
  { role: 'user', content: 'Write the article.' }] };

test('a workspace connects Claude with its own key', () => {
  assert.ok(listWriters().some(writer => writer.id === 'claude'));
  assert.equal(describeWriter('claude', { credentials: {} }).configured, false);
  assert.equal(describeWriter('claude', { credentials: { apiKey: 'test-key' } }).configured, true);
  assert.deepEqual(describeWriter('claude').credentialFields.map(field => field.name), ['apiKey', 'model']);
});

test('Claude answers in the requested schema with the default model', async () => {
  received.length = 0;
  reply = () => ({ status: 200, stopReason: 'end_turn', text: '{"title":"Done"}' });
  const answer = await runWriter('claude', request, { credentials: { apiKey: 'test-key' } });
  assert.equal(answer.text, '{"title":"Done"}');
  assert.equal(answer.model, 'claude-test');
  assert.equal(answer.inputTokens, 12);
  assert.equal(answer.outputTokens, 34);
  const sent = received[0];
  assert.equal(sent.path, '/v1/messages');
  assert.equal(sent.authorization, 'Bearer test-key');
  assert.equal(sent.body.model, defaultClaudeModel);
  assert.equal(sent.body.stream, true);
  assert.equal(sent.body.system, 'Write for Example.');
  assert.deepEqual(sent.body.messages, [{ role: 'user', content: 'Write the article.' }]);
  assert.deepEqual(sent.body.output_config, { format: { type: 'json_schema', schema } });
});

test('a model chosen in the settings replaces the default', async () => {
  received.length = 0;
  await runWriter('claude', request, { credentials: { apiKey: 'test-key', model: 'claude-sonnet-5-5' } });
  assert.equal(received[0].body.model, 'claude-sonnet-5-5');
});

test('a refusal, a cut answer and a refused key read as plain errors', async () => {
  const context = { credentials: { apiKey: 'test-key' } };
  reply = () => ({ status: 200, stopReason: 'refusal', text: '' });
  await assert.rejects(runWriter('claude', request, context), /declined to write this article/);
  reply = () => ({ status: 200, stopReason: 'max_tokens', text: '{"title":' });
  await assert.rejects(runWriter('claude', request, context), /ran out of room/);
  reply = () => ({ status: 401 });
  await assert.rejects(runWriter('claude', request, context), /refused the API key/);
});

test('a writer without a key is never called', async () => {
  await assert.rejects(runWriter('claude', request, { credentials: {} }), /Connect this writing model/);
});

test('the registry refuses an incompatible or duplicate writer', () => {
  assert.throws(() => registerWriter({ version: 2, id: 'other' }), /Incompatible/);
  const writer = { version: 1, id: 'claude', name: 'Copy', credentialFields: [], configured: () => true,
    complete: async () => ({ text: '' }) };
  assert.throws(() => registerWriter(writer), /Duplicate/);
});
