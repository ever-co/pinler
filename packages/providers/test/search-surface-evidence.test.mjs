import assert from 'node:assert/strict';
import { test } from 'node:test';
import { runProvider } from '../dist/index.js';

const project = { domain: 'example.org', market: 'US', language: 'en', credentials: { apiKey: 'fixture' } };
const metadata = { id: 'fixture', status: 'Success' };
for (const [provider, engine] of [['searchapi','google_ai_mode'], ['serpapi','google_ai_mode'], ['serpapi','google_ai_overview']]) {
  test(provider + ' ' + engine + ' explains explicit source IDs independently of array order and answer formatting', async t => {
    const isSearchApi = provider === 'searchapi';
    const isOverview = engine === 'google_ai_overview';
    const text = isSearchApi ? 'answer' : 'snippet';
    const children = isSearchApi ? 'items' : 'list';
    let blocks = [
      { [text]: 'First observed claim.', reference_indexes: [8,8] },
      { [children]: [{ [text]: 'An item under the group.', reference_indexes: [1] }], reference_indexes: [8] },
      { [text]: 'Third observed claim.', reference_indexes: [8] },
      { [text]: 'Fourth observed claim.', reference_indexes: [8] },
    ];
    let refs = [
      { index: 1, link: 'https://example.org/help', title: 'Help' },
      { index: 8, link: 'https://source.example/item', title: 'Source' },
      { index: 4, link: 'https://unlinked.example/other', title: 'Background' },
    ];
    const markdown = 'Supplier Markdown with different formatting.';
    let formatted = markdown;
    t.mock.method(globalThis, 'fetch', async () => {
      const body = { text_blocks: blocks, [isSearchApi ? 'reference_links' : 'references']: refs,
        [isSearchApi ? 'markdown' : 'reconstructed_markdown']: formatted };
      return Response.json({ search_metadata: metadata, ...(isOverview ? { ai_overview: body } : body) });
    });
    const load = async () => (await runProvider(provider,'answers',{ prompt:'Where is the evidence?', engine },project)).observations;
    let rows = await load();
    const citation = url => rows.find(o => o.kind === 'citation' && o.url === url);
    const external = citation('https://source.example/item');
    const base = isOverview ? '/ai_overview/text_blocks' : '/text_blocks';
    assert.equal(rows.find(o => o.kind === 'answer').value, markdown);
    assert.equal(rows.filter(o => o.kind === 'citation').length, 3);
    assert.equal(external.details.attachment, 'provider-block');
    assert.equal(external.details.passageCount, 4);
    assert.deepEqual(external.details.passages.map(p => p.blockPath), [base+'/0',base+'/1',base+'/2']);
    assert.equal(external.details.passages[1].quote, 'An item under the group.');
    assert.equal(external.details.passages[0].referenceIndex, 8);
    assert.equal(external.details.start, undefined);
    assert.deepEqual(citation('https://example.org/help').details.passages, [{
      blockPath: base+'/1/'+children+'/0', referenceIndex: 1, quote: 'An item under the group.' }]);
    assert.equal(citation('https://unlinked.example/other').details.attachment,'source-list');
    assert.equal(rows.find(o=>o.kind==='cited-pages').value,1);

    formatted = '';
    blocks = [{ [text]: 'Recorded text.', reference_indexes: [8,99] }];
    refs = [{ index: 8, link:'https://source.example/item' },{ index:8, link:'https://ambiguous.example/' }];
    rows = await load();
    assert.equal(rows.find(o=>o.kind==='answer').value, 'Recorded text.');
    assert.equal(citation('https://source.example/item').details.attachment,'source-list');
    assert.equal(citation('https://ambiguous.example/').details.passageCount,0);
    assert.equal(rows.find(o=>o.kind==='cited-pages').details.coverage,'partial');
    assert.equal(rows.find(o=>o.kind==='cited-pages').value,null);
    refs = [
      { index: 8, link:'https://maps.google.com/url?target=unknown' },
      { index: 99, link:'https://other.example/line\nbreak' }
    ];
    rows = await load();
    assert.equal(rows.filter(o=>o.kind==='citation').length,0);
    assert.equal(rows.find(o=>o.kind==='cited-pages').details.coverage,'partial');
    refs = undefined;
    assert.equal((await load()).find(o=>o.kind==='cited-pages').details.coverage,'not supplied');
    blocks = [{ undocumented: 'unreadable' }];
    await assert.rejects(load(), /without readable answer text/);
  });
}

test('imported citations cannot assert a supplier block attachment', async () => {
  const forged = { count: 1, passages: [{ blockPath: '/text_blocks/0', referenceIndex: 1, quote: 'A claim.' }] };
  const { observations } = await runProvider('answer-evidence', 'answers', {
    prompt: 'What was observed?', engine: 'Imported search', answer: 'A saved answer.',
    citations: [{ url: 'https://example.org/help', attachment: 'provider-block', ...forged }],
    sourcePassages: { 0: forged }
  }, project);
  const citation = observations.find(o => o.kind === 'citation');
  assert.equal(citation.details.attachment, 'source-list');
  assert.deepEqual(citation.details.passages, []);
});
