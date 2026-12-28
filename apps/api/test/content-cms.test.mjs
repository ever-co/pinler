import assert from 'node:assert/strict';
import { createHmac, randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import pg from 'pg';
import { createApp } from '../dist/app.js';
import { ContentCmsPublisher, ContentCmsSyncService } from '../dist/content-cms-sync.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';
const wordpressPassword = 'abcd efgh ijkl mnop qrst uvwx';
const ghostKey = '6489b0a2c4e5f60718293a4b:' + 'a1'.repeat(32);

function send(response, status, payload) {
  response.writeHead(status, { 'content-type': 'application/json' });
  response.end(JSON.stringify(payload));
}

async function listen(t, handler) {
  const server = createServer(async (request, response) => {
    let raw = '';
    for await (const chunk of request) raw += chunk;
    const payload = raw ? JSON.parse(raw) : {};
    handler(request, response, payload, new URL(request.url, 'http://site'));
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  return 'http://127.0.0.1:' + server.address().port;
}

// A WordPress stand-in installed in the /blog folder, signed in with one application password.
async function wordpressFixture(t) {
  const posts = [];
  const state = { dropCreates: 0 };
  const signedIn = 'Basic ' + Buffer.from('editor:' + wordpressPassword).toString('base64');
  const origin = await listen(t, (request, response, payload, url) => {
    if (request.headers.authorization !== signedIn) {
      return send(response, 401, { code: 'rest_not_logged_in', message: 'Sorry, you are not allowed to do that.' });
    }
    const route = request.method + ' ' + url.pathname;
    if (route === 'GET /blog/wp-json/wp/v2/users/me') {
      return send(response, 200, { name: 'Editor', capabilities: { publish_posts: true } });
    }
    if (route === 'GET /blog/wp-json/wp/v2/posts') {
      return send(response, 200, posts.filter(post => post.slug === url.searchParams.get('slug')));
    }
    if (route === 'POST /blog/wp-json/wp/v2/posts') {
      const id = posts.length + 40;
      const post = { id, link: origin + '/blog/' + payload.slug + '/', ...payload };
      posts.push(post);
      // The site keeps the post but the answer never arrives.
      if (state.dropCreates > 0) {
        state.dropCreates -= 1;
        return response.socket.destroy();
      }
      return send(response, 201, post);
    }
    const match = /^POST \/blog\/wp-json\/wp\/v2\/posts\/(\d+)$/.exec(route);
    if (match) {
      const post = posts.find(item => item.id === Number(match[1]));
      if (!post) return send(response, 404, { code: 'rest_post_invalid_id', message: 'Invalid post ID.' });
      Object.assign(post, payload);
      post.link = origin + '/blog/' + post.slug + '/';
      return send(response, 200, post);
    }
    return send(response, 404, { code: 'rest_no_route', message: 'No route was found.' });
  });
  return { site: origin + '/blog/', posts, state };
}

// A Ghost stand-in that checks the signed token and refuses an edit made from an older version of the post.
async function ghostFixture(t) {
  const posts = [];
  const [keyId, secret] = ghostKey.split(':');
  let clock = Date.parse('2026-12-08T09:00:00.000Z');
  const tick = () => new Date(clock += 1000).toISOString();
  const signed = (header) => {
    const token = /^Ghost (.+)$/.exec(header ?? '')?.[1];
    if (!token) return false;
    const [head, claims, signature] = token.split('.');
    const expected = createHmac('sha256', Buffer.from(secret, 'hex')).update(head + '.' + claims).digest('base64url');
    const { kid } = JSON.parse(Buffer.from(head, 'base64url').toString());
    const { aud, exp } = JSON.parse(Buffer.from(claims, 'base64url').toString());
    return signature === expected && kid === keyId && aud === '/admin/' && exp * 1000 > Date.now();
  };
  const origin = await listen(t, (request, response, payload, url) => {
    if (!signed(request.headers.authorization)) return send(response, 401, { errors: [{ message: 'Invalid token' }] });
    const route = request.method + ' ' + url.pathname;
    if (route === 'GET /ghost/api/admin/site/') return send(response, 200, { site: { title: 'Field Notes' } });
    if (route === 'GET /ghost/api/admin/posts/') return send(response, 200, { posts: posts.slice(0, 1) });
    let match = /^GET \/ghost\/api\/admin\/posts\/slug\/([^/]+)\/$/.exec(route);
    if (match) {
      const post = posts.find(item => item.slug === decodeURIComponent(match[1]));
      if (!post) return send(response, 404, { errors: [{ message: 'Post not found.' }] });
      return send(response, 200, { posts: [post] });
    }
    if (route === 'POST /ghost/api/admin/posts/') {
      const id = 'a'.repeat(23) + posts.length;
      const post = { id, url: origin + '/' + payload.posts[0].slug + '/', updated_at: tick(), ...payload.posts[0] };
      posts.push(post);
      return send(response, 201, { posts: [post] });
    }
    match = /^(GET|PUT) \/ghost\/api\/admin\/posts\/([^/]+)\/$/.exec(route);
    if (match) {
      const post = posts.find(item => item.id === match[2]);
      if (!post) return send(response, 404, { errors: [{ message: 'Post not found.' }] });
      if (match[1] === 'GET') return send(response, 200, { posts: [{ id: post.id, updated_at: post.updated_at }] });
      const change = payload.posts[0];
      if (change.updated_at !== post.updated_at) {
        return send(response, 409, { errors: [{ message: 'Saving failed! Someone else is editing this post.' }] });
      }
      Object.assign(post, change, { updated_at: tick() });
      post.url = origin + '/' + post.slug + '/';
      return send(response, 200, { posts: [post] });
    }
    return send(response, 404, { errors: [{ message: 'Resource not found' }] });
  });
  return { site: origin, posts };
}

const acceptanceDatabase = process.env.PINLER_TEST_DATABASE_URL;

async function start(t, database) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS = 'true';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  if (database) process.env.DATABASE_URL = database;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    delete process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS;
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
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const path = '/projects/' + project.id + '/content';
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
  ] });
  const created = (await request('POST', path + '/headlines/' + added.body.inserted[0].id + '/article',
    { metaDescription: meta, markdown: body })).body;
  const article = path + '/articles/' + created.id;
  const publisher = app.get(ContentCmsPublisher);
  async function settled(connectionId, done) {
    for (let attempt = 0; attempt < 200; attempt++) {
      await publisher.wake();
      const list = (await request('GET', path + '/cms-connections/' + connectionId + '/syncs')).body;
      if (done(list)) return list;
      await delay(50);
    }
    throw new Error('The CMS syncs did not settle.');
  }
  async function approveAndPublish(contentHash) {
    await request('POST', article + '/approve', { contentHash });
    return request('POST', article + '/publish', { contentHash });
  }
  return { app, request, beta, path, article, created, settled, approveAndPublish };
}

const finished = (count) => (list) => list.length === count && list.every(sync => !['queued', 'sending'].includes(sync.state));

test('a connection is checked against the site, and its credentials never come back', { timeout: 60000 }, async t => {
  const wordpress = await wordpressFixture(t);
  const { request, beta, path } = await start(t);
  const connect = (input, key) => request('POST', path + '/cms-connections', input, key);
  assert.match((await connect({ kind: 'wordpress', siteUrl: 'ftp://blog.example.com', user: 'editor',
    password: wordpressPassword })).body.message, /https:\/\//);
  assert.match((await connect({ kind: 'wordpress', siteUrl: 'https://editor:secret@blog.example.com', user: 'editor',
    password: wordpressPassword })).body.message, /user name and password out/);
  assert.match((await connect({ kind: 'wordpress', siteUrl: wordpress.site, user: 'editor' })).body.message,
    /application password/);
  assert.match((await connect({ kind: 'ghost', siteUrl: wordpress.site, key: 'not-a-key' })).body.message, /Admin API key/);
  assert.equal((await connect({ kind: 'medium', siteUrl: wordpress.site })).status, 400);
  assert.equal((await connect({ kind: 'wordpress', siteUrl: wordpress.site, user: 'editor', password: wordpressPassword },
    beta)).status, 404);

  const saved = await connect({ kind: 'wordpress', siteUrl: wordpress.site, user: 'editor', password: wordpressPassword });
  assert.equal(saved.status, 201);
  assert.deepEqual([saved.body.kind, saved.body.siteUrl, saved.body.login, saved.body.publishAs, saved.body.enabled],
    ['wordpress', wordpress.site.replace(/\/$/, ''), 'editor', 'publish', true]);
  assert.ok(!JSON.stringify(saved.body).includes(wordpressPassword.slice(0, 9)));
  assert.equal('credentials' in saved.body, false);
  const listed = (await request('GET', path + '/cms-connections')).body;
  assert.deepEqual(listed.map(connection => connection.id), [saved.body.id]);
  assert.ok(!JSON.stringify(listed).includes(wordpressPassword.slice(0, 9)));

  const connection = path + '/cms-connections/' + saved.body.id;
  assert.deepEqual((await request('POST', connection + '/check')).body,
    { ok: true, message: 'Pinler can publish to ' + wordpress.site.replace(/\/$/, '') + ' as Editor.' });
  assert.equal((await request('POST', connection + '/check', undefined, beta)).status, 404);
  await request('PATCH', connection, { password: 'wrong password here' });
  assert.match((await request('POST', connection + '/check')).body.message, /refused the saved credentials/);
  await request('PATCH', connection, { password: wordpressPassword });
  assert.equal((await request('POST', connection + '/check')).body.ok, true);

  assert.equal((await request('DELETE', connection)).status, 200);
  assert.deepEqual((await request('GET', path + '/cms-connections')).body, []);
  assert.equal((await request('POST', connection + '/check')).status, 404);
});

test('publishing creates a WordPress post, a new version updates it, and unpublishing makes it a draft', { timeout: 90000 }, async t => {
  const wordpress = await wordpressFixture(t);
  const { request, path, article, created, settled, approveAndPublish } = await start(t);
  const connection = (await request('POST', path + '/cms-connections', { kind: 'wordpress', siteUrl: wordpress.site,
    user: 'editor', password: wordpressPassword })).body;

  await approveAndPublish(created.contentHash);
  let syncs = await settled(connection.id, finished(1));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  assert.equal(wordpress.posts.length, 1);
  const [post] = wordpress.posts;
  assert.deepEqual([post.title, post.slug, post.status, post.excerpt],
    ['How to cut no-shows at a salon', 'how-to-cut-no-shows-at-a-salon', 'publish', meta]);
  assert.match(post.content, /<h2>Reminders<\/h2>/);
  assert.equal(syncs[0].remoteUrl, post.link);
  assert.equal(syncs[0].articleTitle, 'How to cut no-shows at a salon');

  const edited = (await request('PATCH', article, { revision: 1, markdown: body + '\n\nOne more <b>line</b>.' })).body;
  await approveAndPublish(edited.contentHash);
  syncs = await settled(connection.id, finished(2));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  assert.equal(wordpress.posts.length, 1);
  assert.match(post.content, /One more &lt;b&gt;line&lt;\/b&gt;\./);

  await request('POST', article + '/unpublish');
  syncs = await settled(connection.id, finished(3));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  assert.equal(post.status, 'draft');
  assert.equal(wordpress.posts.length, 1);
});

test('a post someone else wrote at the same slug is left alone', { timeout: 60000 }, async t => {
  const wordpress = await wordpressFixture(t);
  const { request, beta, path, created, settled, approveAndPublish } = await start(t);
  wordpress.posts.push({ id: 7, slug: 'how-to-cut-no-shows-at-a-salon', title: 'Written by hand', status: 'publish',
    link: wordpress.site + 'how-to-cut-no-shows-at-a-salon/' });
  const connection = (await request('POST', path + '/cms-connections', { kind: 'wordpress', siteUrl: wordpress.site,
    user: 'editor', password: wordpressPassword })).body;
  await approveAndPublish(created.contentHash);
  const syncs = await settled(connection.id, finished(1));
  assert.equal(syncs[0].state, 'failed');
  assert.match(syncs[0].error, /already exists/);
  assert.deepEqual(wordpress.posts.map(post => post.title), ['Written by hand']);
  assert.equal((await request('POST', path + '/cms-syncs/' + syncs[0].id + '/retry', undefined, beta)).status, 404);
});

test('a post the site created without answering is taken up instead of being made twice', { timeout: 90000 }, async t => {
  const wordpress = await wordpressFixture(t);
  const { request, path, created, settled, approveAndPublish } = await start(t);
  const connection = (await request('POST', path + '/cms-connections', { kind: 'wordpress', siteUrl: wordpress.site,
    user: 'editor', password: wordpressPassword })).body;
  wordpress.state.dropCreates = 1;
  await approveAndPublish(created.contentHash);
  let syncs = await settled(connection.id, list => list.length === 1 && list[0].state === 'queued' && list[0].attempts === 1);
  assert.match(syncs[0].error, /could not be reached/);
  assert.equal(wordpress.posts.length, 1);

  await request('POST', path + '/cms-syncs/' + syncs[0].id + '/retry');
  syncs = await settled(connection.id, finished(1));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  assert.equal(wordpress.posts.length, 1);
  assert.equal(syncs[0].remoteId, String(wordpress.posts[0].id));
});

test('posts mark links to other sites nofollow while the content settings ask for it', { timeout: 90000 }, async t => {
  const wordpress = await wordpressFixture(t);
  const { request, path, article, settled, approveAndPublish } = await start(t);
  const saved = await request('POST', path + '/cms-connections', { kind: 'wordpress', siteUrl: wordpress.site,
    user: 'editor', password: wordpressPassword });
  await request('PUT', path + '/settings', { nofollowExternalLinks: true, followedDomains: ['partner.example'] });
  const linked = body + '\n\nSee [pricing](https://slotwise.example.com/pricing), [the blog](https://blog.slotwise.example.com/a), '
    + '[the guide](https://partner.example/guide), [the study](https://research.example/no-shows) and [plans](/plans).';
  const first = (await request('PATCH', article, { revision: 1, markdown: linked })).body;
  await approveAndPublish(first.contentHash);
  let syncs = await settled(saved.body.id, finished(1));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  const [post] = wordpress.posts;
  assert.match(post.content, /<a href="https:\/\/research\.example\/no-shows" rel="nofollow">the study<\/a>/);
  assert.equal(post.content.match(/rel="nofollow"/g).length, 1);

  await request('PUT', path + '/settings', { nofollowExternalLinks: false });
  const second = (await request('PATCH', article, { revision: 2, markdown: linked + '\n\nOne more line.' })).body;
  await approveAndPublish(second.contentHash);
  syncs = await settled(saved.body.id, finished(2));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  assert.match(post.content, /One more line\./);
  assert.doesNotMatch(post.content, /rel=/);
});

test('a video line reaches WordPress as its address and Ghost as a player', { timeout: 90000 }, async t => {
  const wordpress = await wordpressFixture(t);
  const ghost = await ghostFixture(t);
  const { request, path, article, settled, approveAndPublish } = await start(t);
  const onWordpress = (await request('POST', path + '/cms-connections', { kind: 'wordpress', siteUrl: wordpress.site,
    user: 'editor', password: wordpressPassword })).body;
  const onGhost = (await request('POST', path + '/cms-connections', { kind: 'ghost', siteUrl: ghost.site, key: ghostKey })).body;
  const withVideo = body + '\n\n[Reminder texts that work](https://youtu.be/dQw4w9WgXcQ)\n\nAfter the video.';
  const edited = (await request('PATCH', article, { revision: 1, markdown: withVideo })).body;
  await approveAndPublish(edited.contentHash);
  const [toWordpress] = await settled(onWordpress.id, finished(1));
  const [toGhost] = await settled(onGhost.id, finished(1));
  assert.equal(toWordpress.state, 'sent', toWordpress.error);
  assert.equal(toGhost.state, 'sent', toGhost.error);

  const [wordpressPost] = wordpress.posts;
  assert.match(wordpressPost.content, /<p>https:\/\/www\.youtube\.com\/watch\?v=dQw4w9WgXcQ<\/p>/);
  assert.doesNotMatch(wordpressPost.content, /<iframe/);
  const [ghostPost] = ghost.posts;
  assert.match(ghostPost.html, /<iframe src="https:\/\/www\.youtube-nocookie\.com\/embed\/dQw4w9WgXcQ" title="Reminder texts that work" /);
  assert.match(ghostPost.html, /<p>After the video\.<\/p>/);
});

test('Ghost gets the post as a draft when the connection asks for drafts, and edits name the version they change', { timeout: 90000 }, async t => {
  const ghost = await ghostFixture(t);
  const { request, path, article, created, settled, approveAndPublish } = await start(t);
  const saved = await request('POST', path + '/cms-connections', { kind: 'ghost', siteUrl: ghost.site, key: ghostKey,
    publishAs: 'draft' });
  assert.equal(saved.status, 201, JSON.stringify(saved.body));
  const connection = saved.body;
  assert.equal(connection.login, null);
  assert.deepEqual((await request('POST', path + '/cms-connections/' + connection.id + '/check')).body,
    { ok: true, message: 'Pinler can publish to ' + ghost.site + ' as Field Notes.' });

  await approveAndPublish(created.contentHash);
  let syncs = await settled(connection.id, finished(1));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  const [post] = ghost.posts;
  assert.deepEqual([post.title, post.slug, post.status, post.custom_excerpt], ['How to cut no-shows at a salon',
    'how-to-cut-no-shows-at-a-salon', 'draft', meta]);
  assert.match(post.html, /<h2>Reminders<\/h2>/);

  await request('PATCH', path + '/cms-connections/' + connection.id, { publishAs: 'publish' });
  const edited = (await request('PATCH', article, { revision: 1, markdown: body + '\n\nOne more line.' })).body;
  await approveAndPublish(edited.contentHash);
  syncs = await settled(connection.id, finished(2));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  assert.equal(ghost.posts.length, 1);
  assert.equal(post.status, 'published');
  assert.match(post.html, /One more line\./);

  await request('POST', article + '/unpublish');
  syncs = await settled(connection.id, finished(3));
  assert.equal(syncs[0].state, 'sent', syncs[0].error);
  assert.equal(post.status, 'draft');

  // A removed connection takes no new syncs, and its post stays on the site.
  await request('DELETE', path + '/cms-connections/' + connection.id);
  await request('POST', article + '/publish', { contentHash: edited.contentHash });
  assert.equal((await request('GET', path + '/cms-connections/' + connection.id + '/syncs')).status, 404);
  assert.deepEqual([ghost.posts.length, post.status], [1, 'draft']);
});

test('two replicas never start syncs of the same post at once', { timeout: 60000,
  skip: !acceptanceDatabase && 'set PINLER_TEST_DATABASE_URL to a throwaway PostgreSQL database' }, async t => {
  const wordpress = await wordpressFixture(t);
  const { app, request, path, created, approveAndPublish } = await start(t, acceptanceDatabase);
  await app.get(ContentCmsPublisher).beforeApplicationShutdown();
  const connection = (await request('POST', path + '/cms-connections', { kind: 'wordpress', siteUrl: wordpress.site,
    user: 'editor', password: wordpressPassword })).body;
  await approveAndPublish(created.contentHash);
  const client = new pg.Client({ connectionString: acceptanceDatabase });
  await client.connect();
  const { rows: [first] } = await client.query('select id from content_cms_syncs where connection_id = $1', [connection.id]);
  await client.query('insert into content_cms_syncs (connection_id, article_id, event, revision) '
    + 'select connection_id, article_id, event, revision from content_cms_syncs where id = $1', [first.id]);
  // The first claim keeps its transaction open for a second after it marks its sync as sending, like a slow replica.
  await client.query('create or replace function pinler_test_slow_cms_claim() returns trigger language plpgsql as '
    + '$$ begin perform pg_sleep(1); return new; end $$');
  await client.query('create trigger pinler_test_slow_cms_claim after update on content_cms_syncs for each row '
    + 'when (new.id = \'' + first.id + '\' and new.state = \'sending\') execute function pinler_test_slow_cms_claim()');
  t.after(async () => {
    await client.query('drop trigger if exists pinler_test_slow_cms_claim on content_cms_syncs');
    // A later run claims from the same database, so nothing of this one stays queued.
    await client.query('update content_cms_syncs set state = \'failed\', lease = null where connection_id = $1', [connection.id]);
    await client.end();
  });

  const syncs = app.get(ContentCmsSyncService);
  const slow = syncs.claim();
  await delay(200);
  const second = await syncs.claim();
  const claimed = await slow;
  assert.equal(claimed?.sync.id, first.id);
  assert.equal(second, undefined);
});
