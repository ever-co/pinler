import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { createApp } from '../dist/app.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, token = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : undefined };
  }
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const path = '/projects/' + project.id + '/content';
  return { request, beta, path };
}

test('the article address sits on the project domain with the slug in its path', { timeout: 60000 }, async t => {
  const { request, beta, path } = await start(t);
  const save = (articleAddress, token) => request('PATCH', path + '/site', { articleAddress }, token);
  assert.deepEqual((await request('GET', path + '/site')).body,
    { articleAddress: null, indexNow: false, indexNowKey: null, keyLocation: null, updatedAt: null });
  assert.equal((await save('https://slotwise.example.com/blog/{slug}', beta)).status, 404);
  const refusals = [
    ['https://slotwise.example.com/blog/', /Put \{slug\} once/],
    ['https://slotwise.example.com/{slug}/{slug}', /Put \{slug\} once/],
    ['https://elsewhere.example.org/blog/{slug}', /Use an address on slotwise\.example\.com/],
    ['https://{slug}.slotwise.example.com/', /in the path/],
    ['https://{slug}.slotwise.example.com/pinler-sample-slug', /in the path/],
    ['https://slotwise.example.com/pinler-sample-slug#{slug}', /part after #/],
    ['https://slotwise.example.com:8443/blog/{slug}', /Leave the port/],
    ['ftp://slotwise.example.com/{slug}', /must start with https/],
    ['blog/{slug}', /full address/],
  ];
  for (const [address, message] of refusals) {
    const refused = await save(address);
    assert.equal(refused.status, 400, address);
    assert.match(refused.body.message, message, address);
  }
  const saved = await save('  https://www.slotwise.example.com/blog/{slug}  ');
  assert.equal(saved.status, 200);
  assert.equal(saved.body.articleAddress, 'https://www.slotwise.example.com/blog/{slug}');
  assert.ok(saved.body.updatedAt);
  assert.equal((await save('https://slotwise.example.com/articles?slug={slug}')).body.articleAddress,
    'https://slotwise.example.com/articles?slug={slug}');
  // Stored the way the check read it: a backslash, an upper-case host or the default port cannot mean two things.
  assert.equal((await save('https://slotwise.example.com\\@elsewhere.example.org/{slug}')).body.articleAddress,
    'https://slotwise.example.com/@elsewhere.example.org/{slug}');
  assert.equal((await save('HTTPS://Slotwise.Example.com:443/Blog/{slug}')).body.articleAddress,
    'https://slotwise.example.com/Blog/{slug}');
  assert.equal((await save('')).body.articleAddress, null);
  assert.equal((await request('PATCH', path + '/site', {})).body.articleAddress, null);
});

test('IndexNow needs the article address and keeps one key the site serves at its root', { timeout: 60000 }, async t => {
  const { request, beta, path } = await start(t);
  const save = (fields, token) => request('PATCH', path + '/site', fields, token);
  const check = (token) => request('POST', path + '/site/key-check', undefined, token);
  assert.equal((await check()).status, 409);
  const early = await save({ indexNow: true });
  assert.equal(early.status, 400);
  assert.match(early.body.message, /needs the article address/);

  const on = await save({ articleAddress: 'https://www.slotwise.example.com/blog/{slug}', indexNow: true });
  assert.equal(on.status, 200);
  const key = on.body.indexNowKey;
  assert.match(key, /^[a-f0-9]{32}$/);
  assert.equal(on.body.keyLocation, 'https://www.slotwise.example.com/' + key + '.txt');
  const cleared = await save({ articleAddress: null });
  assert.equal(cleared.status, 400);
  assert.match(cleared.body.message, /turn IndexNow off/);

  const off = await save({ indexNow: false });
  assert.deepEqual([off.body.indexNow, off.body.indexNowKey], [false, key]);
  assert.equal((await save({ indexNow: true })).body.indexNowKey, key);
  assert.equal((await check(beta)).status, 404);
  const checked = await check();
  assert.equal(checked.status, 200);
  assert.equal(checked.body.keyLocation, on.body.keyLocation);
  assert.equal(checked.body.found, false);
  assert.match(checked.body.message, /could not reach|public internet addresses|answered/);
});

test('published articles carry their address on the site once the project has one', { timeout: 60000 }, async t => {
  const { request, path } = await start(t);
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
  ] });
  const created = (await request('POST', path + '/headlines/' + added.body.inserted[0].id + '/article',
    { metaDescription: meta, markdown: body })).body;
  const article = path + '/articles/' + created.id;
  await request('POST', article + '/approve', { contentHash: created.contentHash });
  await request('POST', article + '/publish', { contentHash: created.contentHash });
  const slug = 'how-to-cut-no-shows-at-a-salon';

  const before = await request('GET', path + '/published/' + slug);
  assert.equal(before.body.url, null);
  assert.equal(before.body.jsonLd.url, undefined);

  await request('PATCH', path + '/site', { articleAddress: 'https://slotwise.example.com/blog/{slug}' });
  const address = 'https://slotwise.example.com/blog/' + slug;
  const listed = await request('GET', path + '/published');
  assert.deepEqual(listed.body.map(item => item.url), [address]);
  const read = await request('GET', path + '/published/' + slug);
  assert.equal(read.body.url, address);
  assert.deepEqual([read.body.jsonLd.url, read.body.jsonLd.mainEntityOfPage], [address, address]);
});
