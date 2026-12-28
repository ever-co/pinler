import assert from 'node:assert/strict';
import { test } from 'node:test';
import { runProvider } from '../dist/index.js';
const project = { domain: 'example.org', market: 'US', language: 'en' };
const sample = (answer, citations, extra = {}) =>
  runProvider(
    'answer-evidence',
    'answers',
    {
      engine: 'Recorded surface',
      prompt: 'Which documentation explains this?',
      answer,
      citations,
      ...extra,
    },
    project,
  );
const citationsOf = (r) => r.observations.filter((o) => o.kind === 'citation');
const coverageOf = (r) => r.observations.find((o) => o.kind === 'cited-pages');

test('imports an observed model without inferring one from an engine name', async () => {
  const recorded = await sample('Recorded answer', [], { model: '  April model  ' });
  assert.equal(recorded.observations.find((o) => o.kind === 'answer').details.model, 'April model');
  for (const options of [{}, { model: ' ' }]) {
    const legacy = await sample('Recorded answer', undefined, options);
    assert.equal(legacy.observations.find((o) => o.kind === 'answer').details.model, undefined);
  }
  await assert.rejects(sample('Recorded answer', [], { model: 'x'.repeat(201) }));
});

test('explains a supplied span, exact Markdown destination, and a source listed without a passage', async () => {
  const owner = 'https://docs.example.org/a',
    peer = 'https://guide.peer.test/topic',
    other = 'https://peer.test.other.example/notes';
  const answer =
    '  A founder claim has a source.\n\nA [field guide](' +
    peer +
    ') describes record-keeping.\n\n`[code only](' +
    other +
    ')`';
  const start = answer.indexOf('founder claim');
  const r = await sample(
    answer,
    [
      { url: owner, start, end: start + 'founder claim'.length, title: 'Site\u202e title' },
      { url: peer, start: -1, end: 9000 },
      { url: other, excerpt: 'Supplier-only snippet', start: 'bad', end: {} },
    ],
    { comparisonDomains: ['peer.test'] },
  );
  const [owned, competing, unclassified] = citationsOf(r);
  assert.equal(owned.details.relationship, 'project');
  assert.equal(owned.details.attachment, 'provider-span');
  assert.equal(owned.details.start, start);
  assert.doesNotMatch(owned.label, /\u202e/);
  assert.match(owned.details.passages[0].quote, /founder claim has a source/);
  assert.equal(competing.details.relationship, 'competing');
  assert.equal(competing.details.matchedDomain, 'peer.test');
  assert.equal(competing.details.attachment, 'markdown-link');
  assert.equal(competing.details.passages[0].quote, 'A field guide describes record-keeping.');
  assert.equal(unclassified.details.relationship, 'unclassified');
  assert.equal(unclassified.details.attachment, 'source-list');
  assert.deepEqual(unclassified.details.passages, []);
  assert.equal(unclassified.value, 'Supplier-only snippet');
});

test('unavailable, explicitly empty, and partially unreadable source lists have distinct coverage', async () => {
  const answer = 'Text still available to evaluate.';
  assert.equal(coverageOf(await sample(answer, undefined)).value, null);
  const empty = coverageOf(await sample(answer, []));
  assert.equal(empty.value, 0);
  assert.equal(empty.details.coverage, 'supplied');
  const malformed = [null, {}, { url: 'ftp://example.org/' }, { url: 'https://user:pw@example.org/a' }];
  const unknown = await sample(answer, malformed);
  assert.equal(unknown.observations[0].value, answer);
  assert.equal(coverageOf(unknown).value, null);
  assert.equal(coverageOf(unknown).details.invalidSources, 4);
  const mixed = await sample(answer, [...malformed, { url: 'https://example.org/a' }]);
  assert.equal(coverageOf(mixed).value, 1);
  assert.equal(coverageOf(mixed).details.coverage, 'partial');
  assert.equal(coverageOf(mixed).details.countKind, 'minimum observed');
  assert.equal(citationsOf(mixed).length, 1);
});

test('matches repeated explicit references while ignoring Markdown examples and similar destinations', async () => {
  const url = 'https://source.test/guide';
  const answer = [
    'A [first][ref] supports this step.',
    'A [second][ref] covers release.',
    '[ref]: ' + url,
    '`[example](' + url + '/other)`',
    '[another](' + url + '/other-page)',
  ].join('\n\n');
  const [linked, unlinked] = citationsOf(await sample(answer, [url, url + '/other']));
  assert.equal(linked.details.passageCount, 2);
  assert.deepEqual(
    linked.details.passages.map((p) => p.quote),
    ['A first supports this step.', 'A second covers release.'],
  );
  assert.equal(unlinked.details.attachment, 'source-list');
});

test('rebases Unicode annotation offsets within their original supplier blocks', async (t) => {
  const url = 'https://source.test/guide',
    prefix = '🧭 Measured evidence.',
    link = '[[1]](' + url + ')';
  t.mock.method(globalThis, 'fetch', async () =>
    Response.json({
      output: [
        {
          type: 'message',
          content: [
            { type: 'output_text', text: 'Earlier block with a different topic.', annotations: [] },
            {
              type: 'output_text',
              text: prefix + link,
              annotations: [
                {
                  type: 'url_citation',
                  url,
                  start_index: [...prefix].length,
                  end_index: [...(prefix + link)].length,
                },
                { type: 'url_citation', url: 'https://unlinked.test/', start_index: -33, end_index: 4 },
              ],
            },
            { type: 'output_text', text: 'Partial coverage without a source field.' },
          ],
        },
      ],
    }),
  );
  const r = await runProvider(
    'grok-search',
    'answers',
    { prompt: 'Where is the evidence?' },
    {
      ...project,
      credentials: { apiKey: 'contract-fixture', model: 'test-model' },
    },
  );
  const [linked, unlinked] = citationsOf(r);
  assert.equal(linked.details.attachment, 'provider-span');
  assert.equal(r.observations[0].value.slice(linked.details.start, linked.details.end), link);
  assert.match(linked.details.passages[0].quote, /Measured evidence/);
  assert.doesNotMatch(linked.details.passages[0].quote, /Earlier block/);
  assert.equal(unlinked.details.attachment, 'source-list');
  assert.equal(coverageOf(r).value, null);
});

test('a bad supplier URL or cross-section span preserves the usable answer and sources', async (t) => {
  const url = 'https://docs.example.org/guide';
  const blocks = [
    { text: 'Initial context.', annotations: [] },
    {
      text: 'Measured passage from the next block.',
      annotations: [
        { url, start_index: 9, end_index: 16, text: 'passage' },
        { url: 'https://other.test/', start_index: 50, end_index: 55 },
        { url: 'javascript:void(0)' },
      ],
    },
  ];
  t.mock.method(globalThis, 'fetch', async () =>
    Response.json({
      status_code: 20000,
      tasks: [
        {
          status_code: 20000,
          result: [{ items: [{ sections: blocks }] }],
        },
      ],
    }),
  );
  const r = await runProvider(
    'dataforseo',
    'answers',
    { engine: 'chat_gpt', model: 'test-model', prompt: 'What was measured?' },
    {
      ...project,
      credentials: { login: 'fixture', password: 'fixture' },
    },
  );
  const [first, second] = citationsOf(r);
  assert.equal(first.details.attachment, 'provider-span');
  assert.equal(r.observations[0].value.slice(first.details.start, first.details.end), 'passage');
  assert.equal(second.details.attachment, 'source-list');
  assert.equal(coverageOf(r).details.invalidSources, 1);
  assert.equal(coverageOf(r).value, 1);
});
