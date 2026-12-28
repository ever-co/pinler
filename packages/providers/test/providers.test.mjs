import assert from 'node:assert/strict';
import { test } from 'node:test';
import { listProviders, runProvider, registerProvider } from '../dist/index.js';
const ctx = { domain: 'example.org', market: 'US', language: 'en' };
test('snapshot audit links actionable findings back to actual evidence', async () => {
  const r = await runProvider(
    'page-audit',
    'audit',
    {
      html: '<html><head><meta name="robots" content="noindex"></head><body><h1>Research</h1></body></html>',
    },
    ctx,
  );
  assert.ok(r.recommendations.some((x) => x.title.includes('exclusion')));
  assert.ok(r.recommendations.every((x) => x.evidence.every((i) => r.observations[i])));
});
test('citation support, brand mention and referenced domain are distinct observations', async () => {
  const base = {
    engine: 'Manual capture',
    prompt: 'What is available?',
    answer: 'An Example product is listed.',
    brand: 'Example',
  };
  const unknown = await runProvider('answer-evidence', 'answers', base, ctx);
  assert.equal(unknown.observations.find((o) => o.kind === 'cited-pages').value, null);
  const supplied = await runProvider(
    'answer-evidence',
    'answers',
    { ...base, citations: 'https://docs.example.org/source\nhttps://example.org.other.test/article' },
    ctx,
  );
  assert.equal(supplied.observations.filter((o) => o.kind === 'citation').length, 2);
  assert.equal(supplied.observations.find((o) => o.kind === 'mention').value, 1);
  assert.equal(supplied.observations.find((o) => o.kind === 'cited-pages').value, 1);
  assert.equal(
    (
      await runProvider('answer-evidence', 'answers', { ...base, answer: 'Examples grow.' }, ctx)
    ).observations.find((o) => o.kind === 'mention').value,
    0,
  );
});
test('remote collection validates destination and snapshot URLs before fetching', async () => {
  await assert.rejects(
    runProvider('page-audit', 'audit', { url: 'https://elsewhere.test' }, ctx),
    /project domain/,
  );
  await assert.rejects(
    runProvider('page-audit', 'audit', {}, { ...ctx, domain: '127.0.0.1' }),
    /public internet/,
  );
});
test('operator plugin registers without changing domain services', async () => {
  registerProvider({
    version: 1,
    id: 'test-measurement',
    name: 'Measurement',
    operations: { measure: { description: 'Measure', fields: [] } },
    configured: () => true,
    async run() {
      return { observations: [], recommendations: [] };
    },
  });
  assert.ok(listProviders().find((p) => p.id === 'test-measurement'));
  await assert.rejects(runProvider('test-measurement', 'constructor', {}, ctx), /Unsupported/);
});
