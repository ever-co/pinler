import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

process.env.PINLER_WRITER_MODULES = fileURLToPath(new URL('./fixtures/test-writer.cjs', import.meta.url));
const { createApp } = await import('../dist/app.js');
const { ResearchDatabase } = await import('../dist/database.js');
const { AlertWorker } = await import('../dist/alert-worker.js');
const { mentionPitches, mentionProspects, outreachSettings, runs } = await import('../dist/schema.js');
const { PitchesService, PitchWriter } = await import('../dist/pitches.service.js');
const { eq } = await import('drizzle-orm');

const article = '<html lang="en"><head><title>The 9 best salon booking apps</title>'
  + '<meta name="author" content="Dana Reyes"></head><body><nav><a href="/contact">Contact</a></nav><article>'
  + '<p>We tested each app with a small salon team of four people.</p>'
  + '<p>Tips? Write to <a href="mailto:editor@blog.example.org">the editor</a>.</p></article></body></html>';
const contact = '<html><body><p>Reach Dana at dana@blog.example.org or <a href="mailto:tips@blog.example.org">tips</a>.'
  + '</p></body></html>';
const british = '<html lang="en-GB"><body><p>Our favourite booking tools for a busy salon floor.</p></body></html>';
const entries = Array.from({ length: 40 }, (_, index) => '<h4>App ' + index + '</h4><table><tr><td>'
  + 'Booking, reminders and payments for a salon floor of any size, tested for a week. '.repeat(4) + '</td></tr></table>');
const long = '<html><body><article><h1>Every salon booking app we tried</h1>' + entries.join('')
  + '<p>Our last pick is the one small salons keep asking about.</p></article></body></html>';
const served = { '/best-booking': article, '/contact': contact, '/favourites': british, '/every-app': long };

const optOut = 'If you would rather not hear from me about this, reply and I will not write again.';
const body = 'Hi Dana,\n\nYou wrote "We tested each app with a small salon team" and Slotwise was built for that '
  + 'team: https://slotwise.example.com/\n\nWould you add it to the list?';

async function pages(t) {
  const server = createServer((request, response) => {
    const page = served[request.url];
    if (page) {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end(page);
      return;
    }
    response.writeHead(404);
    response.end();
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  return 'http://127.0.0.1:' + server.address().port;
}

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_LISTING_FETCH_ORIGIN = await pages(t);
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  globalThis.testWriter = { requests: [], answer: async () => ({ text: '{}' }) };
  const app = await createApp();
  t.after(async () => {
    await app.close();
    delete process.env.PINLER_LISTING_FETCH_ORIGIN;
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, key = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : undefined };
  }
  const created = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const db = app.get(ResearchDatabase).db;
  async function prospect(address, state = 'shortlisted') {
    const [row] = await db.insert(mentionProspects).values({ projectId: created.id, address,
      host: new URL(address).hostname, title: 'The 9 best salon booking apps', state,
      reasons: [{ kind: 'ranking-list', detail: 'Ranks 2 for "salon booking app"', runId: null, observation: null }] })
      .returning();
    return row;
  }
  return { request, prospect, project: '/projects/' + created.id, beta, db, app };
}

test('a pitch goes from contacts to an approved text the person sends themselves', async t => {
  const { request, prospect, project, beta } = await start(t);
  const page = await prospect('https://blog.example.org/best-booking');
  const contacts = project + '/prospects/' + page.id + '/contacts';
  assert.deepEqual((await request('GET', contacts)).body, { prospectId: page.id, state: null, checkedAt: null,
    contacts: [] });
  const found = await request('POST', contacts + '/refresh');
  assert.equal(found.status, 200, JSON.stringify(found.body));
  assert.equal(found.body.state, 'found');
  const shown = found.body.contacts.map(point => [point.kind, point.value, point.role]);
  assert.deepEqual(shown, [['author', 'Dana Reyes', false], ['contact-page', 'https://blog.example.org/contact', false],
    ['email', 'editor@blog.example.org', true], ['email', 'tips@blog.example.org', true],
    ['email', 'dana@blog.example.org', false]]);
  assert.equal(found.body.contacts.at(-1).page, 'https://blog.example.org/contact');
  assert.equal((await request('GET', contacts, undefined, beta)).status, 404);

  const open = await prospect('https://news.example.net/salons', 'open');
  const refused = await request('POST', project + '/pitches', { prospectId: open.id });
  assert.equal(refused.status, 409);
  assert.equal(refused.body.message, 'Shortlist this prospect first. Pitches go only to pages you chose.');

  const prepared = await request('POST', project + '/pitches', { prospectId: page.id });
  assert.equal(prepared.status, 200, JSON.stringify(prepared.body));
  const pitch = prepared.body;
  assert.equal(pitch.kind, 'add-to-list');
  assert.equal(pitch.recipient, 'editor@blog.example.org');
  assert.equal(pitch.recipientName, 'the editor');
  assert.equal(pitch.targetUrl, 'https://slotwise.example.com/');
  assert.equal(pitch.pageRead, true);
  assert.deepEqual(pitch.checks.map(check => check.code),
    ['missing-subject', 'missing-body', 'no-own-link', 'missing-sender']);
  assert.equal((await request('POST', project + '/pitches', { prospectId: page.id })).body.id, pitch.id);
  const path = project + '/pitches/' + pitch.id;
  assert.match((await request('GET', path)).body.pageText, /a small salon team of four people/);
  assert.equal((await request('GET', path, undefined, beta)).status, 404);

  const outside = await request('PATCH', path, { revision: 1, targetUrl: 'https://rival.example/' });
  assert.equal(outside.status, 400);
  assert.equal((await request('PATCH', path, { revision: 5, subject: 'Hello' })).status, 409);
  const written = await request('PATCH', path, { revision: 1, subject: 'A tenth app for your list', body });
  assert.equal(written.status, 200, JSON.stringify(written.body));
  assert.equal(written.body.revision, 2);
  assert.equal(written.body.origin, 'person');
  assert.deepEqual(written.body.checks.map(check => check.code), ['missing-sender']);
  const unsent = await request('POST', path + '/approve', { contentHash: written.body.contentHash });
  assert.equal(unsent.status, 409);
  assert.match(unsent.body.message, /^Fix these first: Say who the pitch is from/);

  assert.deepEqual((await request('GET', project + '/outreach/sender')).body, { sender: null, defaultOptOut: optOut });
  const sender = await request('PUT', project + '/outreach/sender', { name: 'Marie Laurent', company: 'Slotwise',
    postalAddress: '1 Example Street, Springfield', optOut });
  assert.equal(sender.status, 200, JSON.stringify(sender.body));
  assert.equal(sender.body.pitchesUpdated, 1);
  const signed = (await request('GET', path)).body;
  assert.equal(signed.footer, 'Marie Laurent, Slotwise\n1 Example Street, Springfield\n' + optOut);
  assert.equal(signed.revision, 3);
  assert.deepEqual(signed.checks, []);
  const old = await request('POST', path + '/approve', { contentHash: written.body.contentHash });
  assert.equal(old.status, 409);
  assert.equal(old.body.message, 'The pitch changed since you read it. Read it again and approve what you read.');
  assert.equal((await request('GET', path + '/handoff')).status, 409);
  const approved = await request('POST', path + '/approve', { contentHash: signed.contentHash });
  assert.equal(approved.status, 200, JSON.stringify(approved.body));
  assert.equal(approved.body.state, 'approved');
  assert.equal(approved.body.approved, true);
  const handoff = (await request('GET', path + '/handoff')).body;
  assert.equal(handoff.text, body + '\n\n' + signed.footer);
  assert.ok(handoff.mailto.startsWith('mailto:editor@blog.example.org?subject=A%20tenth%20app'));

  const edited = await request('PATCH', path, { revision: 3, body: body + ' Thanks.' });
  assert.equal(edited.body.state, 'draft');
  assert.equal(edited.body.approved, false);
  const current = edited.body.contentHash;
  assert.equal((await request('POST', path + '/sent', { contentHash: current, via: 'mail-app' })).status, 409);
  await request('POST', path + '/approve', { contentHash: current });
  assert.equal((await request('POST', path + '/sent', { via: 'mail-app' })).status, 400);
  const earlier = await request('POST', path + '/sent', { contentHash: handoff.contentHash, via: 'mail-app' });
  assert.equal(earlier.status, 409);
  assert.equal(earlier.body.message, 'The approved text is not the version you name. Read the hand-off again and '
    + 'record only the text you sent.');
  const sent = await request('POST', path + '/sent', { contentHash: current, via: 'mail-app',
    note: 'From my work address' });
  assert.equal(sent.status, 200, JSON.stringify(sent.body));
  assert.equal(sent.body.state, 'sent');
  assert.equal(sent.body.sentVia, 'mail-app');
  assert.ok(sent.body.sentAt);
  assert.equal((await request('POST', path + '/sent', { contentHash: current, via: 'mail-app' })).status, 200);
  assert.equal((await request('POST', path + '/sent', { contentHash: handoff.contentHash, via: 'copy' })).status, 409);
  const late = await request('PATCH', path, { revision: 4, subject: 'Again' });
  assert.equal(late.status, 409);
  assert.equal(late.body.message, 'This pitch was sent. Prepare a new one for the prospect to write another.');

  const again = await request('POST', project + '/pitches', { prospectId: page.id });
  assert.equal(again.status, 409);
  assert.match(again.body.message, /already has a thread/);
  const other = await prospect('https://blog.example.org/best-booking-again');
  const next = (await request('POST', project + '/pitches', { prospectId: other.id })).body;
  assert.notEqual(next.id, pitch.id);
  const skipped = await request('POST', project + '/pitches/' + next.id + '/skip', { reason: 'Asked enough for now' });
  assert.equal(skipped.body.state, 'skipped');
  assert.equal(skipped.body.skipReason, 'Asked enough for now');
  const listed = (await request('GET', project + '/pitches')).body;
  assert.deepEqual(listed.counts, { draft: 0, approved: 0, sent: 1, skipped: 1 });
  assert.equal(listed.total, 2);
  assert.equal((await request('GET', project + '/pitches?prospectId=' + page.id)).body.total, 1);
  assert.equal(listed.pitches[0].pageText, undefined);
  const drafts = (await request('GET', project + '/pitches?state=draft')).body;
  assert.deepEqual([drafts.total, drafts.pitches.length], [0, 0]);
  assert.equal((await request('GET', project + '/pitches?state=queued')).status, 400);
});

test('a pitch whose page left the shortlist or whose site is blocked cannot be approved, handed off, written or sent',
  async t => {
    const { request, prospect, project, db } = await start(t);
    await request('PUT', project + '/outreach/sender', { name: 'Marie Laurent' });
    await request('PUT', project + '/profile', { name: 'Slotwise', kind: 'saas', summary: 'Salon booking.',
      description: 'Online booking with reminders for salons.', pricing: 'paid', openSource: false, categories: [] });
    await request('PATCH', '/providers/test-writer/settings', { credentials: { apiKey: 'workspace-key' } });
    const page = await prospect('https://blog.example.org/best-booking');
    const pitch = (await request('POST', project + '/pitches', { prospectId: page.id })).body;
    const path = project + '/pitches/' + pitch.id;
    const written = (await request('PATCH', path, { revision: 1, subject: 'A tenth app', body })).body;
    const approved = await request('POST', path + '/approve', { contentHash: written.contentHash });
    assert.equal(approved.status, 200, JSON.stringify(approved.body));

    const reopened = await request('PATCH', project + '/prospects/' + page.id, { state: 'open' });
    assert.equal(reopened.status, 200, JSON.stringify(reopened.body));
    const unlisted = 'This prospect is no longer shortlisted. Shortlist it again under Prospects, or skip this pitch.';
    for (const refused of [await request('GET', path + '/handoff'),
      await request('POST', path + '/approve', { contentHash: written.contentHash }),
      await request('POST', path + '/sent', { contentHash: written.contentHash, via: 'mail-app' }),
      await request('POST', path + '/write', { writerId: 'test-writer' })]) {
      assert.equal(refused.status, 409);
      assert.equal(refused.body.message, unlisted);
    }

    await db.update(mentionProspects).set({ state: 'shortlisted' }).where(eq(mentionProspects.id, page.id));
    await db.update(outreachSettings).set({ blockedDomains: ['example.org'] });
    const blocked = await request('GET', path + '/handoff');
    assert.equal(blocked.status, 409);
    assert.equal(blocked.body.message,
      'You blocked example.org. Unblock it under Blocked sites first, or skip this pitch.');
    const sending = { contentHash: written.contentHash, via: 'mail-app' };
    assert.equal((await request('POST', path + '/sent', sending)).status, 409);

    await db.update(outreachSettings).set({ blockedDomains: [] });
    assert.equal((await request('GET', path + '/handoff')).status, 200);
    const sent = await request('POST', path + '/sent', sending);
    assert.equal(sent.status, 200, JSON.stringify(sent.body));
    await request('PATCH', project + '/prospects/' + page.id, { state: 'open' });
    assert.equal((await request('GET', path + '/handoff')).status, 200);
    assert.equal(globalThis.testWriter.requests.length, 0);
  });

test('skipping a prospect, blocking its site or leaving it out by targeting skips its open pitch with the reason',
  async t => {
    const { request, prospect, project, db } = await start(t);
    await request('PUT', project + '/outreach/sender', { name: 'Marie Laurent' });
    const plain = 'Hi,\n\nSlotwise was built for small salon teams: https://slotwise.example.com/\n\nWould you add it?';
    async function pitched(address) {
      const page = await prospect(address);
      const pitch = (await request('POST', project + '/pitches', { prospectId: page.id })).body;
      const path = project + '/pitches/' + pitch.id;
      const written = (await request('PATCH', path, { revision: 1, subject: 'A tenth app', body: plain })).body;
      const approved = await request('POST', path + '/approve', { contentHash: written.contentHash });
      assert.equal(approved.status, 200, JSON.stringify(approved.body));
      return { page, path };
    }

    const listed = await pitched('https://blog.example.org/best-booking');
    const skipped = await request('PATCH', project + '/prospects/' + listed.page.id,
      { state: 'skipped', skipReason: 'They asked not to be contacted' });
    assert.equal(skipped.status, 200, JSON.stringify(skipped.body));
    const closed = (await request('GET', listed.path)).body;
    assert.deepEqual([closed.state, closed.skipReason], ['skipped', 'They asked not to be contacted']);
    assert.equal((await request('GET', listed.path + '/handoff')).status, 409);

    const favourites = await pitched('https://reviews.example.org/favourites');
    const block = await request('POST', project + '/outreach/blocked-domains', { domains: ['reviews.example.org'] });
    assert.equal(block.body.skipped, 1);
    const blocked = (await request('GET', favourites.path)).body;
    assert.deepEqual([blocked.state, blocked.skipReason], ['skipped', 'Blocked: reviews.example.org.']);
    const late = await request('POST', favourites.path + '/approve', { contentHash: blocked.contentHash });
    assert.equal(late.status, 409);
    assert.equal(late.body.message, 'This pitch was skipped. Prepare a new one for the prospect to write another.');

    const reopened = await pitched('https://news.example.net/salons');
    await db.update(mentionProspects).set({ state: 'open' }).where(eq(mentionProspects.id, reopened.page.id));
    const targeting = (await request('GET', project + '/outreach/targeting')).body;
    await request('PUT', project + '/outreach/targeting', { revision: targeting.revision, skipReasons: ['ranking-list'],
      languages: [] });
    assert.equal((await request('POST', project + '/prospects/refresh')).body.leftOut, 1);
    const untargeted = (await request('GET', reopened.path)).body;
    assert.deepEqual([untargeted.state, untargeted.skipReason], ['skipped', 'Left out by your targeting.']);
  });

test('a site gets one open pitch at a time, even when another of its pages is shortlisted later', async t => {
  const { request, prospect, project } = await start(t);
  const first = await prospect('https://blog.example.org/best-booking');
  const pitch = (await request('POST', project + '/pitches', { prospectId: first.id })).body;
  assert.equal((await request('PATCH', project + '/prospects/' + first.id, { state: 'open' })).status, 200);
  const second = await prospect('https://blog.example.org/salon-tools');
  const refused = await request('POST', project + '/pitches', { prospectId: second.id });
  assert.equal(refused.status, 409);
  assert.equal(refused.body.message, 'blog.example.org already has an open pitch, for '
    + 'https://blog.example.org/best-booking (pitch ' + pitch.id + '). Send or skip that one first, so the site gets '
    + 'one pitch at a time.');
  await request('POST', project + '/pitches/' + pitch.id + '/skip', { reason: 'Moved to the other page' });
  const prepared = await request('POST', project + '/pitches', { prospectId: second.id });
  assert.equal(prepared.status, 200, JSON.stringify(prepared.body));
  assert.equal(prepared.body.prospect.address, 'https://blog.example.org/salon-tools');
});

test('a quote from the end of a long list page, past its tables and h4 entries, is found on the page', async t => {
  const { request, prospect, project } = await start(t);
  await request('PUT', project + '/outreach/sender', { name: 'Marie Laurent' });
  const page = await prospect('https://blog.example.org/every-app');
  const pitch = (await request('POST', project + '/pitches', { prospectId: page.id })).body;
  const path = project + '/pitches/' + pitch.id;
  const read = (await request('GET', path)).body.pageText;
  assert.ok(read.length > 12_000);
  assert.match(read, /App 39/);
  const written = await request('PATCH', path, { revision: 1, subject: 'Another pick', body: 'You wrote "Our last pick '
    + 'is the one small salons keep asking about" and https://slotwise.example.com/ is one of those.' });
  assert.deepEqual(written.body.checks.filter(check => check.severity === 'blocking'), []);
});

test('one person\'s address on a UK site gets a consent warning, and a page that cannot be read holds quotes', async t => {
  const { request, prospect, project } = await start(t);
  await request('PUT', project + '/outreach/sender', { name: 'Marie Laurent' });
  const british = await prospect('https://reviews.example.org/favourites');
  const pitch = (await request('POST', project + '/pitches', { prospectId: british.id,
    recipient: 'Sam@Reviews.example.org', recipientName: 'Sam', kind: 'suggest-resource' })).body;
  assert.equal(pitch.recipient, 'sam@reviews.example.org');
  assert.equal(pitch.kind, 'suggest-resource');
  assert.equal(pitch.consentRegion, 'uk');
  const written = await request('PATCH', project + '/pitches/' + pitch.id, { revision: 1, subject: 'A booking tool',
    body: 'You list "booking tools for a busy salon floor" and https://slotwise.example.com/ is one.' });
  assert.deepEqual(written.body.checks.map(check => check.code),
    ['missing-postal-address', 'missing-opt-out', 'consent-region']);

  const gone = await prospect('https://blog.example.org/removed');
  const unread = (await request('POST', project + '/pitches', { prospectId: gone.id })).body;
  assert.equal(unread.pageRead, false);
  assert.equal(unread.recipient, null);
  const quoted = await request('PATCH', project + '/pitches/' + unread.id, { revision: 1, subject: 'Hello',
    body: 'You said "this page lists every tool" and https://slotwise.example.com/ fits.' });
  assert.equal(quoted.body.checks[0].code, 'page-unread');
  assert.match(quoted.body.checks[0].message, /Prepare the pitch again to read the page once more/);

  served['/removed'] = '<html><body><p>You said this page lists every tool we know.</p></body></html>';
  t.after(() => delete served['/removed']);
  const again = await request('POST', project + '/pitches', { prospectId: gone.id });
  assert.equal(again.status, 200, JSON.stringify(again.body));
  assert.deepEqual([again.body.id, again.body.pageRead, again.body.revision], [unread.id, true, 2]);
  assert.deepEqual(again.body.checks.filter(check => check.severity === 'blocking'), []);
  assert.match((await request('GET', project + '/pitches/' + unread.id)).body.pageText, /lists every tool we know/);
});

test('a write still waiting in the queue is dropped when the pitch is skipped or approved, before any token is spent',
  async t => {
    const { request, prospect, project, db, app } = await start(t);
    await app.get(PitchWriter).beforeApplicationShutdown();
    const pitches = app.get(PitchesService);
    await request('PUT', project + '/outreach/sender', { name: 'Marie Laurent' });
    await request('PUT', project + '/profile', { name: 'Slotwise', kind: 'saas', summary: 'Salon booking.',
      description: 'Online booking with reminders for salons.', pricing: 'paid', openSource: false, categories: [] });
    await request('PATCH', '/providers/test-writer/settings', { credentials: { apiKey: 'workspace-key' } });
    const page = await prospect('https://blog.example.org/best-booking');
    const queue = (id) => db.update(mentionPitches).set({ writerId: 'test-writer', writeState: 'queued',
      writeRequestedAt: new Date() }).where(eq(mentionPitches.id, id));

    const first = (await request('POST', project + '/pitches', { prospectId: page.id })).body;
    const firstPath = project + '/pitches/' + first.id;
    assert.equal((await request('POST', firstPath + '/write', { writerId: 'test-writer' })).status, 202);
    await request('POST', firstPath + '/skip', { reason: 'Wrong page' });
    const skipped = (await request('GET', firstPath)).body;
    assert.deepEqual([skipped.writing.state, skipped.writing.error],
      ['failed', 'The pitch was skipped before writing started, so nothing was written.']);
    assert.equal(await pitches.claim(), undefined);

    const second = (await request('POST', project + '/pitches', { prospectId: page.id })).body;
    const path = project + '/pitches/' + second.id;
    const written = (await request('PATCH', path, { revision: 1, subject: 'A tenth app', body })).body;
    await queue(second.id);
    const approved = (await request('POST', path + '/approve', { contentHash: written.contentHash })).body;
    assert.deepEqual([approved.state, approved.writing.state, approved.writing.error],
      ['approved', 'failed', 'The pitch was approved before writing started, so nothing was written.']);
    await queue(second.id);
    assert.equal(await pitches.claim(), undefined);
    const again = await request('POST', path + '/write', { writerId: 'test-writer' });
    assert.equal(again.status, 409);
    assert.equal(again.body.message,
      'This pitch is approved, so Pinler does not write over it. Edit it to make it a draft again, then ask.');

    const other = await prospect('https://news.example.net/salons');
    const third = (await request('POST', project + '/pitches', { prospectId: other.id })).body;
    await queue(third.id);
    await request('PATCH', project + '/prospects/' + other.id, { state: 'skipped', skipReason: 'Not about salons' });
    const dropped = (await request('GET', project + '/pitches/' + third.id)).body;
    assert.deepEqual([dropped.state, dropped.writing.state], ['skipped', 'failed']);
    assert.equal(await pitches.claim(), undefined);
    assert.equal(globalThis.testWriter.requests.length, 0);
  });

test('Pinler writes a pitch with the model the workspace connected, and says why when it cannot', async t => {
  const { request, prospect, project } = await start(t);
  const page = await prospect('https://blog.example.org/best-booking');
  const pitch = (await request('POST', project + '/pitches', { prospectId: page.id })).body;
  const path = project + '/pitches/' + pitch.id;
  const noProfile = await request('POST', path + '/write', { writerId: 'test-writer' });
  assert.equal(noProfile.status, 409);
  assert.match(noProfile.body.message, /^Save a product profile first/);
  await request('PUT', project + '/profile', { name: 'Slotwise', kind: 'saas', summary: 'Salon booking.',
    description: 'Online booking with reminders for salons.', pricing: 'paid', openSource: false, categories: [] });
  assert.equal((await request('POST', path + '/write', { writerId: 'test-writer' })).status, 409);
  await request('PATCH', '/providers/test-writer/settings', { credentials: { apiKey: 'workspace-key' } });

  async function finished() {
    for (let attempt = 0; attempt < 200; attempt += 1) {
      const current = (await request('GET', path)).body;
      const done = current.writing?.state === 'done' || current.writing?.state === 'failed';
      if (done) return current;
      await sleep(50);
    }
    assert.fail('The pitch was not written.');
  }
  globalThis.testWriter.answer = async () => ({ text: 'Not a pitch', model: 'test-model' });
  const queued = await request('POST', path + '/write', { writerId: 'test-writer' });
  assert.equal(queued.status, 202, JSON.stringify(queued.body));
  const failed = await finished();
  assert.equal(failed.writing.error, 'The model answered with something other than a pitch. Try again.');
  assert.equal(failed.revision, 1);

  globalThis.testWriter.answer = async () => ({ text: JSON.stringify({ subject: 'A tenth app', body }),
    model: 'test-model', inputTokens: 700, outputTokens: 120 });
  await request('POST', path + '/write', { writerId: 'test-writer' });
  const done = await finished();
  assert.equal(done.writing.state, 'done');
  assert.equal(done.writing.outputTokens, 120);
  assert.equal(done.origin, 'pinler');
  assert.equal(done.body, body);
  assert.equal(done.revision, 2);
  const prompt = globalThis.testWriter.requests.at(-1).request.messages.map(message => message.content).join('\n');
  assert.match(prompt, /a small salon team of four people/);
  assert.match(prompt, /Ranks 2 for "salon booking app"/);
  assert.match(prompt, /Offer no money/);
});

test('a draft an agent hands over raises one alert per hand-over', async t => {
  const { request, prospect, project, app, db } = await start(t);
  const rule = await request('POST', project + '/alert-rules', { trigger: 'pitch-drafted', sinkId: 'inbox' });
  assert.equal(rule.status, 200, JSON.stringify(rule.body));
  const page = await prospect('https://blog.example.org/best-booking');
  let pitch = (await request('POST', project + '/pitches', { prospectId: page.id })).body;
  const path = project + '/pitches/' + pitch.id;
  const signed = body + '\n\nMarie';
  async function alerts() {
    await app.get(AlertWorker).wake();
    return (await request('GET', project + '/alerts')).body;
  }
  pitch = (await request('PATCH', path, { revision: pitch.revision, subject: 'A tenth app', body })).body;
  assert.deepEqual(await alerts(), [], 'the person writing raises nothing');
  pitch = (await request('POST', path + '/draft', { revision: pitch.revision, subject: 'A tenth app', body: signed })).body;
  assert.equal(pitch.origin, 'agent');
  const handedOver = pitch.revision;
  const first = await alerts();
  assert.deepEqual(first.map(alert => [alert.trigger, alert.providerId, alert.capability, alert.delivery]),
    [['pitch-drafted', 'pinler', 'pitch-draft', 'delivered']]);
  pitch = (await request('POST', path + '/draft', { revision: pitch.revision, subject: 'A tenth app for you',
    body: signed })).body;
  assert.equal((await alerts()).length, 1, 'the agent saving its own draft again raises nothing');
  pitch = (await request('PATCH', path, { revision: pitch.revision, body })).body;
  assert.equal(pitch.origin, 'person');
  pitch = (await request('POST', path + '/draft', { revision: pitch.revision, subject: 'A tenth app', body: signed })).body;
  assert.equal((await alerts()).length, 2, 'taking the draft over again after the person edited it raises again');
  const recorded = await db.select().from(runs).where(eq(runs.capability, 'pitch-draft'));
  const facts = recorded.map(run => [run.status, run.input.pitchId, run.input.revision, run.observations[0].url,
    run.observations[0].details]).sort((left, right) => left[2] - right[2]);
  const details = { pitchId: pitch.id, purpose: 'pitch', writer: 'agent' };
  assert.deepEqual(facts, [['completed', pitch.id, handedOver, page.address, details],
    ['completed', pitch.id, pitch.revision, page.address, details]]);
});

test('several pitches are approved at once, each by the hash of the version read', async t => {
  const { request, prospect, project, beta } = await start(t);
  await request('PUT', project + '/outreach/sender', { name: 'Marie Laurent' });
  await request('PUT', project + '/profile', { name: 'Slotwise', kind: 'saas', summary: 'Salon booking.',
    description: 'Online booking with reminders for salons.', pricing: 'paid', openSource: false, categories: [] });
  async function written(address) {
    const page = await prospect(address);
    const pitch = (await request('POST', project + '/pitches', { prospectId: page.id })).body;
    return (await request('PATCH', project + '/pitches/' + pitch.id, { revision: 1, subject: 'A tenth app', body })).body;
  }
  const first = await written('https://blog.example.org/best-booking');
  const second = await written('https://reviews.example.net/best-booking');
  const batch = project + '/pitches/approve';
  const result = await request('POST', batch, { pitches: [
    { pitchId: first.id, contentHash: first.contentHash },
    { pitchId: second.id, contentHash: 'f'.repeat(64) },
    { pitchId: 'first', contentHash: first.contentHash }] });
  assert.equal(result.status, 200, JSON.stringify(result.body));
  assert.deepEqual(result.body.approved.map(pitch => [pitch.id, pitch.state, pitch.approved]),
    [[first.id, 'approved', true]]);
  assert.deepEqual(result.body.skipped, [
    { index: 1, pitchId: second.id, reason: 'The pitch changed since you read it. Read it again and approve what you read.' },
    { index: 2, pitchId: null, reason: 'Give the id of a pitch.' }]);
  assert.deepEqual(result.body.summary, { approved: 1, skipped: 2 });
  assert.equal((await request('GET', project + '/pitches/' + second.id)).body.approved, false);

  const again = await request('POST', batch, { pitches: [{ pitchId: first.id, contentHash: first.contentHash },
    { pitchId: second.id, contentHash: second.contentHash }] });
  assert.deepEqual(again.body.summary, { approved: 2, skipped: 0 });
  assert.equal((await request('POST', batch, { pitches: [] })).status, 400);
  assert.equal((await request('POST', batch, { pitches: [{ pitchId: first.id, contentHash: first.contentHash }] },
    beta)).status, 404);
});
