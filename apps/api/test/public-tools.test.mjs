import { test } from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { createApp } from '../dist/app.js';
import { networkOf, PublicToolLimits } from '../dist/public-tools-limits.js';

const savedEnv = { ...process.env };

async function fakeModel(reply) {
  const received = [];
  const server = createServer((req, res) => {
    let body = '';
    req.on('data', (chunk) => { body += chunk; });
    req.on('end', () => {
      received.push({ url: req.url, authorization: req.headers.authorization, body: JSON.parse(body) });
      res.setHeader('content-type', 'application/json');
      res.end(JSON.stringify({ choices: [{ message: { content: reply } }] }));
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return { received, base: 'http://127.0.0.1:' + server.address().port + '/v1', close: () => server.close() };
}

test('free tools answer without an account, within limits, and only for public addresses', { timeout: 60000 }, async (t) => {
  const token = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha: token });
  process.env.PINLER_DATA_DIR = 'memory://';
  process.env.PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER = 'x-test-client';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.PINLER_PUBLIC_TOOLS_ORIGINS;
  delete process.env.PINLER_PUBLIC_TOOLS_MODEL_URL;
  delete process.env.PINLER_PUBLIC_TOOLS_MODEL;
  process.env.DATAFORSEO_LOGIN = '';
  process.env.DATAFORSEO_PASSWORD = '';
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  const baseFetch = globalThis.fetch;
  t.after(async () => {
    globalThis.fetch = baseFetch;
    await app.close();
    process.env = { ...savedEnv };
  });
  const call = async (path, { method = 'GET', body, client = '198.51.100.7', headers = {} } = {}) => {
    const response = await fetch(origin + '/v1/public-tools' + path, {
      method,
      headers: { 'x-test-client': client, ...(body ? { 'content-type': 'application/json' } : {}), ...headers },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    let json = null;
    if (response.status !== 204) json = await response.json();
    return { status: response.status, headers: response.headers, body: json };
  };

  const catalog = await call('');
  assert.equal(catalog.status, 200);
  const available = Object.fromEntries(catalog.body.tools.map((tool) => [tool.id, tool.available]));
  assert.equal(available.outline, true);
  assert.equal(available['title-ideas'], false);
  assert.equal(available['keyword-difficulty'], false);
  const crawler = await call('/crawler');
  assert.match(crawler.body.userAgent, /^EverPinler\//);
  assert.equal(crawler.body.robotsToken, 'EverPinler');

  const robotsText = 'User-agent: *\nDisallow: /cart\n';
  const robots = await call('/robots-txt', { method: 'POST', body: { text: robotsText, paths: ['/cart', '/'], crawlers: ['Googlebot'] } });
  assert.equal(robots.status, 200);
  assert.equal(robots.body.source, null);
  assert.deepEqual(robots.body.matrix.map((row) => row.results[0].allowed), [false, true]);
  assert.equal((await call('/robots-txt', { method: 'POST', body: {} })).status, 400);
  assert.equal((await call('/robots-txt', { method: 'POST', body: { text: 'x', url: 'example.com' } })).status, 400);
  assert.equal((await call('/robots-txt', { method: 'POST', body: { url: 'http://10.0.0.2/' }, client: '203.0.113.50' })).status, 422);
  const faq = await call('/structured-data', { method: 'POST', body: { kind: 'faq', fields: { items: [{ question: 'Q?', answer: 'A.' }] } } });
  assert.equal(faq.status, 200);
  assert.equal(faq.body.json['@type'], 'FAQPage');
  assert.match(faq.body.script, /application\/ld\+json/);
  assert.equal((await call('/structured-data', { method: 'POST', body: { kind: 'recipe', fields: {} } })).status, 400);
  const readable = await call('/readability', { method: 'POST', body: { text: 'The cat sat. The dog ran.' } });
  assert.equal(readable.status, 200);
  assert.equal(readable.body.sentences, 2);

  const preflight = await call('/outline', { method: 'OPTIONS', headers: { origin: 'https://pinler.com', 'access-control-request-method': 'GET' } });
  assert.equal(preflight.status, 204);
  assert.equal(preflight.headers.get('access-control-allow-origin'), 'https://pinler.com');
  const foreign = await call('/crawler', { headers: { origin: 'https://elsewhere.example' } });
  assert.equal(foreign.headers.get('access-control-allow-origin'), null);
  assert.equal((await call('/outline?url=example.com', { headers: { origin: 'https://pinler.com' } })).headers.get('cache-control'), 'no-store');

  assert.equal((await call('/outline')).status, 400);
  assert.equal((await call('/broken-links?url=example.com&pages=11')).status, 400);
  const typo = await call('/outline?url=' + encodeURIComponent('not a site'));
  assert.equal(typo.status, 422);
  for (const address of ['http://127.0.0.1:4310/v1/projects', 'http://169.254.169.254/latest/meta-data/', 'http://[::1]/', 'http://10.1.2.3/']) {
    const refused = await call('/canonical?url=' + encodeURIComponent(address), { client: '203.0.113.9' });
    assert.equal(refused.status, 422, address);
    assert.match(refused.body.message, /public internet addresses|ports 80 and 443/);
  }

  for (let used = 4; used < 30; used++) {
    assert.equal((await call('/outline?url=http://10.0.0.1/', { client: '203.0.113.9' })).status, 422);
  }
  const limited = await call('/outline?url=http://10.0.0.1/', { client: '203.0.113.9' });
  assert.equal(limited.status, 429);
  assert.ok(Number(limited.headers.get('retry-after')) > 0);
  assert.equal(limited.body.message, 'You have run 30 of these checks in 10 minutes.');
  assert.equal((await call('/sitemap-urls?url=http://10.0.0.1/', { client: '203.0.113.10' })).status, 422);
  const workspace = await call('/outline?url=http://10.0.0.1/', { client: '203.0.113.9', headers: { authorization: 'Bearer ' + token } });
  assert.equal(workspace.status, 422);
  assert.equal((await call('/outline?url=http://10.0.0.1/', { headers: { authorization: 'Bearer ' + 'x'.repeat(40) } })).status, 401);

  assert.equal((await call('/title-ideas', { method: 'POST', body: { keyword: 'time tracking' } })).status, 503);
  assert.equal((await call('/keyword-difficulty', { method: 'POST', body: { keywords: ['a'] } })).status, 503);
  assert.equal((await call('/keyword-difficulty', { method: 'POST', body: { keywords: [] } })).status, 400);

  const model = await fakeModel('{"ideas": ["Time Tracking for Small Teams: A Practical Guide", "1. Time tracking", "x".repeat(10), "Time Tracking for Small Teams: A Practical Guide"]}'.replace('"x".repeat(10)', '"Short"'));
  t.after(() => model.close());
  process.env.PINLER_PUBLIC_TOOLS_MODEL_URL = model.base;
  process.env.PINLER_PUBLIC_TOOLS_MODEL = 'writer';
  process.env.PINLER_PUBLIC_TOOLS_MODEL_KEY = 'operator-model-key';
  const titles = await call('/title-ideas', { method: 'POST', body: { keyword: 'time tracking', tone: 'how-to', audience: 'small teams' } });
  assert.equal(titles.status, 200);
  assert.deepEqual(titles.body.ideas.map((idea) => [idea.text, idea.fits]), [
    ['Time Tracking for Small Teams: A Practical Guide', true], ['Time tracking', false], ['Short', false],
  ]);
  assert.equal(model.received[0].url, '/v1/chat/completions');
  assert.equal(model.received[0].authorization, 'Bearer operator-model-key');
  assert.equal(model.received[0].body.model, 'writer');
  assert.match(model.received[0].body.messages[1].content, /Keyword: time tracking\nAudience: small teams/);
  assert.equal((await call('/title-ideas', { method: 'POST', body: { keyword: 'x', tone: 'clickbait' } })).status, 400);
  const descriptions = await call('/meta-descriptions', { method: 'POST', body: { title: 'Time tracking guide', summary: 'How to start.' } });
  assert.equal(descriptions.status, 200);
  assert.equal(descriptions.body.range.max, 155);

  process.env.DATAFORSEO_LOGIN = 'operator';
  process.env.DATAFORSEO_PASSWORD = 'secret';
  globalThis.fetch = async (url, init) => {
    if (!String(url).startsWith('https://api.dataforseo.com/')) return baseFetch(url, init);
    return new Response(JSON.stringify({ status_code: 20000, tasks: [{ status_code: 20000, result: [{ items: [
      { keyword: 'time tracking', keyword_info: { search_volume: 9900 }, keyword_properties: { keyword_difficulty: 71 } },
    ] }] }] }), { headers: { 'content-type': 'application/json' } });
  };
  const keysOnly = await call('');
  assert.equal(keysOnly.body.tools.find((tool) => tool.id === 'keyword-difficulty').available, false);
  assert.equal((await call('/keyword-difficulty', { method: 'POST', body: { keywords: ['a'] } })).status, 503);
  process.env.PINLER_PUBLIC_TOOLS_KEYWORD_DAILY_LIMIT = '100';
  const optedIn = await call('');
  assert.equal(optedIn.body.tools.find((tool) => tool.id === 'keyword-difficulty').available, true);
  const difficulty = await call('/keyword-difficulty', { method: 'POST', body: { keywords: ['Time tracking', 'time tracking '], market: 'GB' } });
  assert.equal(difficulty.status, 200);
  assert.deepEqual(difficulty.body.keywords.map((row) => [row.keyword, row.difficulty, row.searchVolume]), [['time tracking', 71, 9900]]);
  assert.equal(difficulty.body.market, 'GB');

  process.env.PINLER_PUBLIC_TOOLS = 'off';
  assert.equal((await call('')).status, 404);
  assert.equal((await call('/outline?url=example.com')).status, 404);
});

test('counts IPv6 visitors per /64 and refuses past the per-network and daily limits', () => {
  assert.equal(networkOf('2001:db8:1:2:aaaa::1'), '2001:db8:1:2::/64');
  assert.equal(networkOf('2001:db8::5'), '2001:db8:0:0::/64');
  assert.equal(networkOf('::ffff:192.0.2.4'), '192.0.2.4');
  let now = Date.UTC(2026, 11, 8, 23, 0);
  const rules = {
    check: { perClient: 2, windowMs: 60_000, concurrent: 1 },
    model: { perClient: 5, windowMs: 60_000, concurrent: 5, dailyEnv: 'PINLER_TEST_DAILY', dailyDefault: 3 },
  };
  const limits = new PublicToolLimits(rules, () => now);
  assert.equal(limits.take('check', 'a'), null);
  assert.equal(limits.take('check', 'b')?.status, 503);
  limits.release('check');
  assert.equal(limits.take('check', 'a'), null);
  limits.release('check');
  const used = limits.take('check', 'a');
  assert.equal(used.status, 429);
  assert.equal(used.retryAfterSeconds, 60);
  now += 61_000;
  assert.equal(limits.take('check', 'a'), null);
  limits.release('check');
  for (const client of ['x', 'y', 'z']) {
    assert.equal(limits.take('model', client), null);
    limits.release('model');
  }
  const daily = limits.take('model', 'w');
  assert.equal(daily.status, 429);
  assert.equal(daily.retryAfterSeconds, 3600 - 61);
  now = Date.UTC(2026, 11, 9, 0, 1);
  assert.equal(limits.take('model', 'w'), null);
});

async function startTools(t, env) {
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha: randomBytes(32).toString('base64url') });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  Object.assign(process.env, env);
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  t.after(async () => {
    await app.close();
    process.env = { ...savedEnv };
  });
  return (path, { method = 'GET', body, headers = {} } = {}) => fetch(origin + '/v1/public-tools' + path, {
    method,
    headers: { ...(body ? { 'content-type': 'application/json' } : {}), ...headers },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
}

test('counts a forwarded address list by its last entry, the one the proxy added', { timeout: 60000 }, async (t) => {
  const call = await startTools(t, { PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER: 'x-forwarded-for' });
  const siteCheck = (forwarded) => call('/broken-links?scope=site&url=http://10.0.0.1/', { headers: { 'x-forwarded-for': forwarded } });
  for (const madeUp of ['192.0.2.1', '192.0.2.2', '192.0.2.3']) {
    assert.equal((await siteCheck(madeUp + ', 198.51.100.20')).status, 422);
  }
  assert.equal((await siteCheck('192.0.2.4, 198.51.100.20')).status, 429);
  assert.equal((await siteCheck('192.0.2.4, 198.51.100.21')).status, 422);
});

test('a cached catalog answer varies by origin, whether or not the origin may read it', { timeout: 60000 }, async (t) => {
  const call = await startTools(t, {});
  for (const headers of [{}, { origin: 'https://elsewhere.example' }, { origin: 'https://pinler.com' }]) {
    const response = await call('', { headers });
    assert.equal(response.headers.get('cache-control'), 'public, max-age=300');
    assert.match(response.headers.get('vary') ?? '', /\bOrigin\b/i, JSON.stringify(headers));
  }
});

test('refuses FAQ and Q&A fields longer than the MCP tool allows', { timeout: 60000 }, async (t) => {
  const call = await startTools(t, {});
  const build = (kind, fields) => call('/structured-data', { method: 'POST', body: { kind, fields } });
  const faq = (answer) => ({ items: [{ question: 'What is it?', answer }] });
  assert.equal((await build('faq', faq('a'.repeat(5000)))).status, 200);
  const longAnswer = await build('faq', faq('<a'.repeat(2501)));
  assert.equal(longAnswer.status, 400);
  assert.match(JSON.stringify(await longAnswer.json()), /answers up to 5,000/);
  const manyPairs = Array.from({ length: 101 }, (_, index) => ({ question: 'Q' + index + '?', answer: 'A.' }));
  assert.equal((await build('faq', { items: manyPairs })).status, 400);
  const question = { name: 'How do I start?', text: 'Steps please.' };
  assert.equal((await build('qa', { question, answers: [{ text: 'b'.repeat(10_000) }] })).status, 200);
  assert.equal((await build('qa', { question, answers: [{ text: 'b'.repeat(10_001) }] })).status, 400);
  assert.equal((await build('qa', { question: { name: 'q'.repeat(401) }, answers: [] })).status, 400);
  const manyAnswers = Array.from({ length: 51 }, () => ({ text: 'Yes.' }));
  assert.equal((await build('qa', { question, answers: manyAnswers })).status, 400);
});
