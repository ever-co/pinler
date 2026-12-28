import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';

const { createApp } = await import('../dist/app.js');

async function start(t) {
  const tokens = { alpha: randomBytes(32).toString('hex') };
  process.env.PINLER_API_KEYS = JSON.stringify(tokens);
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const base = (await app.getUrl()) + '/v1';
  async function api(method, path, body) {
    const headers = { authorization: 'Bearer ' + tokens.alpha, 'content-type': 'application/json' };
    const response = await fetch(base + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }
  const project = (await api('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com', market: 'GB' })).body;
  return { api, path: '/projects/' + project.id + '/content' };
}

const filler = Array.from({ length: 320 }, (_, index) => 'word' + index).join(' ');
const barbers = {
  name: 'Barbers by city',
  fields: [
    { name: 'city', label: 'City', type: 'text', required: true },
    { name: 'shops', type: 'number' },
    { name: 'streets', type: 'list' },
  ],
  headlineTemplate: 'Online booking for barbers in {{city}}',
  metaTemplate: 'Book a barber in {{city}} online{{#if shops}}, with {{shops}} shops taking bookings{{/if}}, and stop losing chairs to no-shows.',
  bodyTemplate: 'Barbers in {{city}} lose chairs to no-shows.\n\n## Streets\n\n{{#each streets}}- {{this}}\n{{/each}}\n' + filler,
};

test('a page set makes one draft article per row, outside the writing queue', { timeout: 90_000 }, async t => {
  const { api, path } = await start(t);
  const broken = await api('POST', path + '/page-sets', { ...barbers, bodyTemplate: 'Hello\n{{town}}' });
  assert.deepEqual([broken.status, broken.body.message],
    [400, 'The page template, line 2: "town" is not a field of this page set.']);
  const twice = await api('POST', path + '/page-sets', { ...barbers, name: 'Twice', fields: [{ name: 'city' }, { name: 'city' }] });
  assert.deepEqual([twice.status, twice.body.message], [400, 'Field 2: "city" is used twice.']);

  const created = await api('POST', path + '/page-sets', barbers);
  assert.equal(created.status, 201, JSON.stringify(created.body));
  const set = created.body;
  assert.deepEqual(set.fields[1], { name: 'shops', label: 'shops', type: 'number', required: false });
  assert.deepEqual([set.rows, set.made], [0, 0]);
  const again = await api('POST', path + '/page-sets', barbers);
  assert.deepEqual([again.status, again.body.message], [409, 'Another page set is already called "Barbers by city".']);

  await api('POST', path + '/headlines', { headlines: [{ headline: 'Online booking for barbers in York' }] });
  const added = await api('POST', path + '/page-sets/' + set.id + '/rows', { rows: [
    { city: 'Leeds', shops: '12', streets: ['Briggate', 'Call Lane'] },
    { shops: 3 },
    { city: 'Bristol' },
    { city: 'Bath', town: 'Bath' },
    { city: 'York' },
  ] });
  assert.equal(added.status, 201, JSON.stringify(added.body));
  assert.deepEqual(added.body.summary, { inserted: 3, skipped: 2 });
  assert.deepEqual(added.body.skipped, [{ index: 1, reason: 'It needs a value for "city".' },
    { index: 3, reason: '"town" is not a field of this page set.' }]);
  const rows = (await api('GET', path + '/page-sets/' + set.id + '/rows')).body;
  assert.deepEqual(rows.map(row => row.values.city), ['Leeds', 'Bristol', 'York']);
  assert.deepEqual(rows[0].values, { city: 'Leeds', shops: 12, streets: ['Briggate', 'Call Lane'] });

  const preview = await api('POST', path + '/page-sets/' + set.id + '/preview', { values: rows[0].values });
  assert.equal(preview.status, 200, JSON.stringify(preview.body));
  assert.equal(preview.body.headline, 'Online booking for barbers in Leeds');
  assert.equal(preview.body.slug, 'online-booking-for-barbers-in-leeds');
  assert.equal(preview.body.metaDescription,
    'Book a barber in Leeds online, with 12 shops taking bookings, and stop losing chairs to no-shows.');
  assert.ok(preview.body.markdown.startsWith('Barbers in Leeds lose chairs to no-shows.\n\n## Streets\n\n- Briggate\n- Call Lane\n'));
  assert.equal(preview.body.refusal, null);
  assert.ok(Array.isArray(preview.body.checks));
  const taken = await api('POST', path + '/page-sets/' + set.id + '/preview', { values: { city: 'York' } });
  assert.equal(taken.body.refusal, 'The queue already has "Online booking for barbers in York".');
  const invalid = await api('POST', path + '/page-sets/' + set.id + '/preview', { values: { shops: 2 } });
  assert.deepEqual([invalid.status, invalid.body.message], [400, 'It needs a value for "city".']);

  const made = await api('POST', path + '/page-sets/' + set.id + '/pages', {});
  assert.equal(made.status, 200, JSON.stringify(made.body));
  assert.deepEqual(made.body.summary, { made: 2, skipped: 1, remaining: 1 });
  assert.deepEqual(made.body.skipped, [{ rowId: rows[2].id,
    reason: 'The queue already has "Online booking for barbers in York".' }]);
  const [leeds] = made.body.made;
  assert.equal(leeds.rowId, rows[0].id);
  const article = (await api('GET', path + '/articles/' + leeds.article.id)).body;
  assert.deepEqual([article.origin, article.state, article.title, article.slug],
    ['template', 'draft', 'Online booking for barbers in Leeds', 'online-booking-for-barbers-in-leeds']);
  assert.equal(article.headline.state, 'written');
  const queue = (await api('GET', path + '/queue')).body;
  assert.deepEqual(queue.items.map(item => item.headline), ['Online booking for barbers in York']);
  const read = (await api('GET', path + '/page-sets/' + set.id)).body;
  assert.deepEqual([read.rows, read.made], [3, 2]);

  const nothing = await api('POST', path + '/page-sets/' + set.id + '/pages', {});
  assert.deepEqual(nothing.body.summary, { made: 0, skipped: 1, remaining: 1 });

  const removed = await api('DELETE', path + '/page-sets/' + set.id + '/rows/' + rows[0].id);
  assert.equal(removed.status, 200, JSON.stringify(removed.body));
  const gone = await api('DELETE', path + '/page-sets/' + set.id);
  assert.deepEqual([gone.status, gone.body.rows, gone.body.made], [200, 2, 1]);
  assert.equal((await api('GET', path + '/page-sets/' + set.id)).status, 404);
  assert.equal((await api('GET', path + '/articles/' + leeds.article.id)).status, 200);
});

test('a row that no longer fits the changed fields is skipped with the reason', { timeout: 90_000 }, async t => {
  const { api, path } = await start(t);
  const set = (await api('POST', path + '/page-sets', barbers)).body;
  await api('POST', path + '/page-sets/' + set.id + '/rows', { rows: [{ city: 'Leeds' }, { city: 'Hull', shops: 4 }] });
  const changed = await api('PATCH', path + '/page-sets/' + set.id, {
    fields: [...barbers.fields.slice(0, 1), { name: 'shops', type: 'number', required: true }, barbers.fields[2]] });
  assert.equal(changed.status, 200, JSON.stringify(changed.body));
  const rows = (await api('GET', path + '/page-sets/' + set.id + '/rows')).body;
  const made = (await api('POST', path + '/page-sets/' + set.id + '/pages', { rows: [rows[0].id] })).body;
  assert.deepEqual(made.skipped, [{ rowId: rows[0].id, reason: 'It needs a value for "shops".' }]);
  assert.deepEqual(made.summary, { made: 0, skipped: 1, remaining: 2 });
  const refused = await api('PATCH', path + '/page-sets/' + set.id, { fields: [{ name: 'town' }] });
  assert.deepEqual([refused.status, refused.body.message],
    [400, 'The headline template, line 1: "city" is not a field of this page set.']);
});
