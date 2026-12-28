import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { promises as dns } from 'node:dns';
import { test } from 'node:test';
import { createApp } from '../dist/app.js';

test('a project gets one token, and a TXT record holding it proves ownership until it is taken away', { timeout: 60_000 }, async t => {
  const tokens = { alpha: randomBytes(32).toString('hex'), beta: randomBytes(32).toString('hex') };
  process.env.PINLER_API_KEYS = JSON.stringify(tokens);
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const records = new Map();
  const asked = [];
  t.mock.method(dns, 'resolveTxt', async host => {
    asked.push(host);
    if (!records.has(host)) throw Object.assign(new Error('queryTxt ENODATA ' + host), { code: 'ENODATA' });
    return records.get(host);
  });
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const base = (await app.getUrl()) + '/v1';
  async function api(method, path, tenant = 'alpha') {
    const response = await fetch(base + path, { method, headers: { authorization: 'Bearer ' + tokens[tenant] } });
    return { status: response.status, body: await response.json() };
  }
  const project = (await fetch(base + '/projects', { method: 'POST', headers: { authorization: 'Bearer ' + tokens.alpha,
    'content-type': 'application/json' }, body: JSON.stringify({ name: 'Slotwise', domain: 'slotwise.invalid' }) })
    .then(response => response.json()));
  const path = '/projects/' + project.id + '/ownership';

  const first = await api('GET', path);
  assert.equal(first.status, 200);
  const { token } = first.body;
  assert.match(token, /^[A-Za-z0-9_-]{24}$/);
  assert.deepEqual(first.body, { domain: 'slotwise.invalid', token,
    record: { type: 'TXT', host: 'slotwise.invalid', value: 'pinler-site-verification=' + token },
    metaTag: '<meta name="pinler-site-verification" content="' + token + '">', verified: false, method: null,
    verifiedAt: null, checkedAt: null, problems: [] });
  assert.equal((await api('GET', path)).body.token, token);
  assert.equal((await api('GET', path, 'beta')).status, 404);
  assert.equal((await api('POST', path + '/check', 'beta')).status, 404);
  assert.deepEqual(asked, []);

  const missing = await api('POST', path + '/check');
  assert.equal(missing.status, 200);
  assert.deepEqual([missing.body.verified, missing.body.method, missing.body.problems[0]],
    [false, null, 'slotwise.invalid has no TXT record yet.']);
  assert.equal(missing.body.problems[1], 'https://slotwise.invalid/ has no address in DNS yet.');
  assert.ok(missing.body.checkedAt);

  records.set('slotwise.invalid', [['pinler-site-verification=' + token]]);
  const proven = await api('POST', path + '/check');
  assert.deepEqual([proven.body.verified, proven.body.method, proven.body.problems], [true, 'dns', []]);
  const again = await api('POST', path + '/check');
  assert.equal(again.body.verifiedAt, proven.body.verifiedAt);
  assert.deepEqual((await api('GET', path)).body.verified, true);

  records.delete('slotwise.invalid');
  const lapsed = await api('POST', path + '/check');
  assert.deepEqual([lapsed.body.verified, lapsed.body.method, lapsed.body.verifiedAt], [false, null, null]);
  assert.deepEqual(asked, ['slotwise.invalid', 'slotwise.invalid', 'slotwise.invalid', 'slotwise.invalid']);
});
