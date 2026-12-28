import assert from 'node:assert/strict';
import { test } from 'node:test';
import { runProvider } from '../dist/index.js';

const ctx = { domain: 'museum.example', market: 'US', language: 'en', credentials: { apiKey: 'fixture' } };
const source = (n, extra) => ({ title: 'Reference ' + n, url: 'https://source.example/' + n, ...extra });
test('the research adapter resolves documented single and grouped markers to their original ordered sources', async t => {
  let content = [
    '🕰 Opening time [[2, 1, 2]].',
    'Seasonal changes [[2]]. Other days [[2]]. Holidays [[2]].',
    'Examples: `[[3]]`, \\[[3]], [[[3]]], [a link [[3]]](https://other.example/).',
    '', '~~~', 'Illustrative [[3]]', '~~~', '', '<code>[[3]]</code>'
  ].join('\n');
  let sources = [source(1, { snippets: ['', 'Extract from the published page.'] }), source(2), source(3)];
  t.mock.method(globalThis, 'fetch', async () => Response.json({ output: { content, content_type: 'text', sources } }));
  const load = async () => (await runProvider('you-research', 'answers', { prompt:'Where are the sources?' }, ctx)).observations;
  const rows = await load();
  const citations = rows.filter(row => row.kind === 'citation');
  assert.equal(citations[0].value, 'Extract from the published page.');
  assert.equal(citations[0].details.attachment, 'provider-marker');
  assert.equal(citations[0].details.passages[0].referenceNumber, 1);
  assert.equal(citations[1].details.passageCount, 4);
  assert.equal(citations[1].details.passages.length, 3);
  const first = citations[1].details.passages[0];
  assert.equal(content.slice(first.start, first.end), '[[2, 1, 2]]');
  assert.equal(first.quote, '🕰 Opening time [[2, 1, 2]].');
  assert.equal(citations[2].details.attachment, 'source-list');
  assert.equal(rows.find(row => row.kind === 'cited-pages').value, 0);
  content = 'Research [[1, 84]].';
  const partial = await load();
  assert.equal(partial.find(row => row.kind === 'citation').details.passageCount, 1);
  assert.equal(partial.find(row => row.kind === 'cited-pages').details.coverage, 'partial');
  assert.equal(partial.find(row => row.kind === 'cited-pages').value, null);
  sources = undefined;
  const omitted = await load();
  assert.equal(omitted.find(row => row.kind === 'cited-pages').details.coverage, 'not supplied');
  const imported = await runProvider('answer-evidence', 'answers', { engine:'Archive', prompt:'Q?', answer:content,
    citations:[source(1)] }, ctx);
  assert.equal(imported.observations.find(row => row.kind === 'citation').details.attachment, 'source-list');
});
