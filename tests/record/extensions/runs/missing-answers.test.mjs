// SPDX-License-Identifier: Apache-2.0
// Supplier answers no old test holds (T518), written by hand from what the old readers accept, and read by the old
// providers under `record-hooks.mjs`: the recorded result is what the old code made of each one. Every answer is made
// up; the fake below serves them by address and by the question or keyword of the request.
import test from 'node:test';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const old = (path) => import(pathToFileURL(join(process.env.G22_OLD_CODE, path)).href);
const { runProvider } = await old('packages/providers/dist/index.js');

const project = { domain: 'shop.example.test', market: 'US', language: 'en' };
const keyed = (credentials) => ({ ...project, credentials });

const sse = (chunks) => chunks.map((chunk) => 'data: ' + (typeof chunk === 'string' ? chunk : JSON.stringify(chunk)) + '\n\n').join('');
const delta = (content, extra = {}) => ({ model: 'brave-g22', choices: [{ delta: { content }, ...extra }] });
const citation = (url, title, snippet) => '<citation>' + JSON.stringify({ url, title, snippet }) + '</citation>';

// The streamed answers of the first answer service, by question.
const streams = {
  'g22 usage and cost': sse([
    delta('Ships in two days ' + citation('https://shop.example.test/shipping', 'Shipping', 'Two days.') + '. '),
    delta('Returns take a week ' + citation('https://other.example.test/returns', 'Returns', 'A week.') + '.'),
    delta('<usage>' + JSON.stringify({ 'X-Request-Total-Cost': 0.0042 }) + '</usage>', { finish_reason: 'stop' }),
    '[DONE]',
  ]),
  'g22 cut stream': sse([delta('Ships in two days'), delta(' and returns')]),
  'g22 broken citation': sse([
    delta('Ships in two days <citation>{"url": "https://shop.example.test/</citation>.'),
    delta('', { finish_reason: 'stop' }),
    '[DONE]',
  ]),
  'g22 two models': sse([delta('Ships in two days.'), { model: 'brave-other', choices: [{ delta: { content: '' }, finish_reason: 'stop' }] }]),
  'g22 stream failure': sse([delta('Ships'), { error: { message: 'made-up failure' } }]),
};
const overLimit = 'x'.repeat(2_000_001);

// Rows of the data supplier with a missing number, for five link and domain operations.
const target = 'shop.example.test';
const competitorRows = [
  { domain: 'one.example.test', intersections: 41, avg_position: 7.5 },
  { domain: 'two.example.test', avg_position: 12 },
  { domain: 'three.example.test', intersections: null, avg_position: null },
];
const keywordRow = (keyword, volume) => ({
  keyword_data: { keyword, keyword_info: { ...(volume !== undefined && { search_volume: volume }), cpc: 0.5 } },
  first_domain_serp_element: { type: 'organic', rank_group: 2, rank_absolute: 3, url: 'https://one.example.test/a' },
  second_domain_serp_element: null,
});
const commercialRows = {
  'dataforseo_labs/google/competitors_domain/live': competitorRows,
  'dataforseo_labs/google/domain_rank_overview/live': [
    { metrics: { organic: { count: 13, etv: null, pos_1: 2, pos_2_3: undefined, is_new: 'three' } } },
  ],
  'dataforseo_labs/google/domain_intersection/live': [
    keywordRow('packing case', 320), keywordRow('packing crate'), keywordRow('packing box', -4),
  ],
  'backlinks/backlinks/live': [
    { domain_from: 'guide.example.test', url_from: 'https://guide.example.test/a', url_to: 'https://shop.example.test/', anchor: 'cases', dofollow: true },
    { url_from: 'https://blog.example.test/b', url_to: 'https://shop.example.test/x', dofollow: false },
    { domain_from: 'news.example.test', url_from: 'not a link', url_to: 'https://shop.example.test/y', anchor: '' },
  ],
  'backlinks/domain_intersection/live': [
    { domain_intersection: { 1: { target: 'guide.example.test', backlinks: 9 } } },
    { domain_intersection: { 1: { target: 'blog.example.test' } } },
    { domain_intersection: { 1: { target: 'news.example.test', backlinks: 2.5 } } },
  ],
};

function supplierAnswer(path, request) {
  const envelope = (task) => Response.json({ status_code: 20000, tasks: [{ id: 'g22-task', cost: 0.01, ...task }] });
  if (path === 'serp/google/organic/live/advanced') {
    if (request.keyword === 'g22 failed rank task') return envelope({ status_code: 40501, status_message: 'Invalid Field', cost: 0, result: null });
    return Response.json({ status_code: 40100, status_message: 'Made-up refusal.', tasks: [] });
  }
  if (path.endsWith('/llm_responses/live')) {
    if (request.user_prompt === 'g22 unreadable answer') return new Response('<html>Gateway</html>', { headers: { 'content-type': 'text/html' } });
    return envelope({ status_code: 20000, result: [{ model_name: 'g22-model', items: [{ sections: [{ text: '   ' }] }] }] });
  }
  const items = commercialRows[path];
  return envelope({ status_code: 20000, result: [{ total_count: 3, items_count: items.length, items, location_code: 2840 }] });
}

// Pages of a Google report: `rows` rows in all, served 500 at a time; the analytics answer gives no row count.
function reportAnswer(url, body, rows) {
  const analytics = url.includes('analyticsdata');
  const offset = Number(analytics ? body.offset : body.startRow);
  const count = Math.max(0, Math.min(500, rows - offset));
  const made = Array.from({ length: count }, (_, at) => {
    const n = offset + at + 1;
    if (analytics) return { dimensionValues: [{ value: '/page-' + n }], metricValues: [{ value: String(n % 7) }, { value: '1' }] };
    return { keys: ['question ' + n, 'https://shop.example.test/page-' + n], clicks: n % 5, impressions: 10, ctr: 0.1, position: 4.5 };
  });
  return Response.json({ rows: made });
}

// Websites written without a scheme: the old reader takes a word sign as a letter, a digit or an underscore of ASCII.
const placeRows = [
  ['ascii', 'store_1.example.test/menu'], ['accented', 'caf\u00e9.example.test/menu'], ['capital accented', 'CAF\u00c9.EXAMPLE.TEST'],
  ['encoded', 'xn--caf-dma.example.test'], ['with a scheme and an accent', 'https://caf\u00e9.example.test/'],
].map(([id, website]) => ({ place_id: 'g22-' + id.replaceAll(' ', '-'), name: 'Place ' + id, website, rating: 4.5, reviews: 3 }));

globalThis.fetch = async (input, init = {}) => {
  const url = String(input?.url ?? input);
  const body = typeof init.body === 'string' ? JSON.parse(init.body) : undefined;
  if (url === 'https://api.search.brave.com/res/v1/chat/completions') {
    const question = body.messages[0].content;
    if (question === 'g22 over the byte limit') return new Response(overLimit, { headers: { 'content-type': 'text/event-stream' } });
    return new Response(streams[question], { headers: { 'content-type': 'text/event-stream' } });
  }
  if (url === 'https://api.exa.ai/answer') {
    return Response.json({
      answer: 'Ships in two days from the main store.',
      citations: [{ url: 'https://shop.example.test/shipping', title: 'Shipping', snippet: 'Two days.' }],
      costDollars: { total: 0.005, search: { neural: 0.005 } },
    });
  }
  if (url === 'https://api.x.ai/v1/responses') {
    return Response.json({
      output: [{ type: 'message', content: [{ type: 'output_text', text: 'Ships in two days.', annotations: [
        { type: 'url_citation', url: 'https://shop.example.test/shipping', title: 'Shipping', start_index: 0, end_index: 17 },
      ] }] }],
    });
  }
  if (url.startsWith('https://places.supplier.example/v1/places/search')) return Response.json({ data: placeRows, meta: { count: placeRows.length } });
  if (url.startsWith('https://api.dataforseo.com/v3/')) return supplierAnswer(url.slice(30), body[0]);
  if (url.includes('googleapis.com')) return reportAnswer(url, body, 5000);
  throw new Error('No made-up answer for ' + url);
};

const brave = keyed({ apiKey: 'made-up-brave' });
for (const prompt of [...Object.keys(streams), 'g22 over the byte limit']) {
  test('first answer service: ' + prompt, async () => {
    await runProvider('brave-answers', 'answers', { prompt, brand: 'Shop' }, brave).catch(() => undefined);
  });
}

test('second answer service reports its cost', async () => {
  await runProvider('exa-answer', 'answers', { prompt: 'g22 reported cost', brand: 'Shop' }, keyed({ apiKey: 'made-up-exa' }));
});

test('third answer service answers without naming a model', async () => {
  const context = keyed({ apiKey: 'made-up-xai', model: 'grok-g22' });
  await runProvider('grok-search', 'answers', { prompt: 'g22 no model named', brand: 'Shop' }, context);
});

test('third answer service with no model saved', async () => {
  await runProvider('grok-search', 'answers', { prompt: 'g22 no model saved' }, keyed({ apiKey: 'made-up-xai' })).catch(() => undefined);
});

const supplier = keyed({ login: 'made-up-login', password: 'made-up-password' });
test('a failed rank task', async () => {
  await runProvider('dataforseo', 'rank', { keyword: 'g22 failed rank task' }, supplier).catch(() => undefined);
});
test('a refused rank envelope', async () => {
  await runProvider('dataforseo', 'rank', { keyword: 'g22 refused envelope' }, supplier).catch(() => undefined);
});
for (const prompt of ['g22 unreadable answer', 'g22 blank answer']) {
  test('data supplier answers: ' + prompt, async () => {
    const input = { engine: 'chat_gpt', prompt, model: 'g22-model' };
    await runProvider('dataforseo', 'answers', input, supplier).catch(() => undefined);
  });
}
for (const [operation, input] of [
  ['competitors', {}], ['domain', {}], ['keyword-gap', { competitor: 'one.example.test' }], ['links', {}],
  ['link-gap', { competitor: 'one.example.test' }],
]) {
  test('rows with a missing number: ' + operation, async () => {
    await runProvider('dataforseo', operation, input, supplier).catch(() => undefined);
  });
}

test('places whose websites carry accented letters', async () => {
  process.env.PRISM_PLACES_API_ORIGIN = 'https://places.supplier.example';
  process.env.PRISM_PLACES_API_KEY = 'made-up-places';
  await runProvider('prism-places', 'places', { query: 'coffee', near: 'Lyon', limit: 5 }, project);
});

const week = { startDate: '2026-01-01', endDate: '2026-01-07' };
test('5,000 rows of the search report', async () => {
  const credentials = { domain: target, siteUrl: 'sc-domain:shop.example.test', accessToken: 'made-up-access' };
  await runProvider('search-console', 'performance', week, { ...project, credentials });
});
test('5,000 rows of the analytics report, without a row count', async () => {
  const credentials = { domain: target, propertyId: '4242', accessToken: 'made-up-access' };
  await runProvider('google-analytics', 'traffic', week, { ...project, credentials });
});
