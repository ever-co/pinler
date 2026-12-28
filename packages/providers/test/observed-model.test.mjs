import assert from 'node:assert/strict';
import { test } from 'node:test';
import { runProvider } from '../dist/index.js';

const input = { prompt: 'How is this measured?', model: 'configured-alias', engine: 'claude' };
const project = {
  domain: 'example.org', market: 'US', language: 'en', tenantId: 'fixture',
  credentials: { login: 'fixture', password: 'fixture', apiKey: 'fixture', model: input.model },
};

const protocols = {
  dataforseo: (model) => Response.json({ status_code: 20000, tasks: [{
    status_code: 20000, result: [{ model_name: model, datetime: '2025-03-01 01:20:30 +02:00',
      items: [{ sections: [{ text: 'Recorded answer.' }] }] }],
  }] }),
  'grok-search': (model) => Response.json({ model,
    output: [{ type: 'message', content: [{ type: 'output_text', text: 'Recorded answer.' }] }],
  }),
  'brave-answers': (model) => new Response('data: ' + JSON.stringify({
    model, choices: [{ delta: { content: 'Recorded answer.' }, finish_reason: 'stop' }],
  }) + '\n\ndata: [DONE]\n\n'),
};

for (const [id, response] of Object.entries(protocols)) {
  test(id + ' distinguishes the configured model from the response identifier', async (t) => {
    let returned;
    t.mock.method(globalThis, 'fetch', () => response(returned));
    for (const reported of [undefined, '  ', 'observed-v2', input.model]) {
      returned = reported;
      const run = await runProvider(id, 'answers', input, project);
      for (const { details } of run.observations) {
        assert.equal(details.requestedModel, id === 'brave-answers' ? 'brave' : input.model);
        assert.equal(details.model, reported?.trim() || undefined);
        assert.equal(details.modelSource, reported?.trim() ? 'provider' : undefined);
        if (id === 'dataforseo') assert.equal(details.observedAt, '2025-03-01T01:20:30+02:00');
      }
    }
  });
}

test('a stream with conflicting model identifiers preserves the answer and omits an ambiguous model', async (t) => {
  const events = ['a','b'].map((model) => 'data: ' + JSON.stringify({
    model, choices: [{ delta: { content: model } }],
  }));
  t.mock.method(globalThis, 'fetch', () => new Response([...events, 'data: [DONE]'].join('\n\n')));
  const { observations } = await runProvider('brave-answers', 'answers', input, project);
  assert.equal(observations[0].value, 'ab');
  assert.equal(observations[0].details.model, undefined);
});
