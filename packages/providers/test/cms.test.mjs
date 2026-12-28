import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { CmsError, ghostClient, ghostKeyValid, ghostToken, wordpressClient } from '../dist/index.js';

async function serve(t, handler) {
  const server = createServer(async (request, response) => {
    let raw = '';
    for await (const chunk of request) raw += chunk;
    const send = (status, payload) => {
      response.writeHead(status, { 'content-type': 'application/json' });
      response.end(JSON.stringify(payload));
    };
    const json = (request.headers['content-type'] ?? '').startsWith('application/json');
    let body = raw || null;
    if (raw && json) body = JSON.parse(raw);
    handler({ method: request.method, url: new URL(request.url, 'http://site'), headers: request.headers, body }, send, response);
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  return 'http://127.0.0.1:' + server.address().port;
}

test('WordPress: check, create, update, draft and a post that is gone', async (t) => {
  const posts = new Map();
  const seen = [];
  const site = await serve(t, ({ method, url, headers, body }, send) => {
    seen.push(method + ' ' + url.pathname + url.search);
    if (headers.authorization !== 'Basic ' + Buffer.from('maker:abcd efgh').toString('base64')) {
      return send(401, { code: 'rest_not_logged_in', message: 'You are not currently logged in.' });
    }
    if (url.pathname === '/blog/wp-json/wp/v2/users/me') return send(200, { name: 'Maker', capabilities: { publish_posts: true } });
    if (method === 'GET' && url.pathname === '/blog/wp-json/wp/v2/posts') {
      const found = [...posts.values()].filter((post) => post.slug === url.searchParams.get('slug'));
      return send(200, found.map((post) => ({ id: post.id, link: post.link })));
    }
    if (method === 'POST' && url.pathname === '/blog/wp-json/wp/v2/posts') {
      const post = { ...body, id: posts.size + 7, link: 'https://example.com/blog/' + body.slug + '/' };
      posts.set(post.id, post);
      return send(201, post);
    }
    const match = /^\/blog\/wp-json\/wp\/v2\/posts\/(\d+)$/.exec(url.pathname);
    if (match && method === 'POST') {
      const post = posts.get(Number(match[1]));
      if (!post) return send(404, { code: 'rest_post_invalid_id', message: 'Invalid post ID.' });
      Object.assign(post, body);
      return send(200, post);
    }
    send(404, { code: 'rest_no_route', message: 'No route was found.' });
  });
  const client = wordpressClient(site + '/blog', { user: 'maker', password: 'abcd efgh' }, { allowPrivate: true });
  assert.deepEqual(await client.check(), { name: 'Maker', canPublish: true });
  assert.equal(await client.findBySlug('salon-no-shows'), null);
  const post = { title: 'Salons & <no-shows>', slug: 'salon-no-shows', html: '<p>Body</p>', excerpt: 'Why "clients" miss', status: 'publish' };
  const created = await client.create(post);
  assert.deepEqual(created, { id: '7', url: 'https://example.com/blog/salon-no-shows/' });
  assert.equal(posts.get(7).title, 'Salons &amp; &lt;no-shows&gt;');
  assert.equal(posts.get(7).excerpt, 'Why &quot;clients&quot; miss');
  assert.deepEqual(await client.findBySlug('salon-no-shows'), created);
  assert.deepEqual(await client.update('7', { ...post, html: '<p>Edited</p>' }), created);
  assert.equal(posts.get(7).content, '<p>Edited</p>');
  assert.equal(await client.draft('7'), true);
  assert.equal(posts.get(7).status, 'draft');
  assert.equal(await client.update('99', post), null);
  assert.equal(await client.draft('99'), false);
  assert.ok(seen.includes('GET /blog/wp-json/wp/v2/users/me?context=edit'));

  const refused = wordpressClient(site + '/blog', { user: 'maker', password: 'wrong' }, { allowPrivate: true });
  await assert.rejects(refused.check(), (error) => error instanceof CmsError && !error.retry && /refused the saved credentials/.test(error.message));
  const missing = wordpressClient(site, { user: 'maker', password: 'abcd efgh' }, { allowPrivate: true });
  await assert.rejects(missing.check(), (error) => error instanceof CmsError && !error.retry && /no WordPress REST API/.test(error.message));
});

test('WordPress: a busy site is retried and a refusal says why', async (t) => {
  let status = 503;
  const site = await serve(t, (_request, send) => send(status, { code: 'x', message: 'Sorry,\n  you are not allowed to create posts as this user.' }));
  const client = wordpressClient(site, { user: 'maker', password: 'x' }, { allowPrivate: true });
  const post = { title: 'T', slug: 't', html: '', excerpt: '', status: 'draft' };
  await assert.rejects(client.create(post), (error) => error.retry && /answered 503/.test(error.message));
  status = 400;
  await assert.rejects(client.create(post), (error) => !error.retry && /It said: Sorry, you are not allowed/.test(error.message));
  status = 301;
  await assert.rejects(client.create(post), (error) => !error.retry && /answered from another address/.test(error.message));
});

test('WordPress: a cover is uploaded once, described each time and set as the featured image', async (t) => {
  const media = [];
  const posts = new Map();
  const seen = [];
  const site = await serve(t, ({ method, url, headers, body }, send, response) => {
    seen.push(method + ' ' + url.pathname);
    if (url.pathname === '/photos/chair.jpg') {
      response.writeHead(200, { 'content-type': 'image/jpeg; charset=binary' });
      return response.end('jpeg-bytes');
    }
    if (url.pathname === '/photos/drawing.svg') {
      response.writeHead(200, { 'content-type': 'image/svg+xml' });
      return response.end('<svg/>');
    }
    if (method === 'GET' && url.pathname === '/wp-json/wp/v2/media') {
      return send(200, media.filter((item) => item.slug === url.searchParams.get('slug')).map((item) => ({ id: item.id })));
    }
    if (method === 'POST' && url.pathname === '/wp-json/wp/v2/media') {
      const file = /^attachment; filename="([^"]+)"$/.exec(headers['content-disposition'])[1];
      const item = { id: media.length + 40, slug: file.replace(/\.\w+$/, ''), file, type: headers['content-type'], bytes: body,
        source_url: 'https://example.com/uploads/' + file };
      media.push(item);
      return send(201, item);
    }
    const described = /^\/wp-json\/wp\/v2\/media\/(\d+)$/.exec(url.pathname);
    if (described && method === 'POST') {
      const item = media.find((entry) => entry.id === Number(described[1]));
      Object.assign(item, body);
      return send(200, item);
    }
    if (method === 'POST' && url.pathname === '/wp-json/wp/v2/posts') {
      const post = { ...body, id: 7, link: 'https://example.com/salon-no-shows/' };
      posts.set(7, post);
      return send(201, post);
    }
    if (method === 'POST' && url.pathname === '/wp-json/wp/v2/posts/7') {
      Object.assign(posts.get(7), body);
      return send(200, posts.get(7));
    }
    send(404, { code: 'rest_no_route', message: 'No route was found.' });
  });
  const client = wordpressClient(site, { user: 'maker', password: 'x' }, { allowPrivate: true });
  const cover = { url: site + '/photos/chair.jpg', alt: 'An empty salon chair',
    credit: 'Photo: Lena & Co, CC BY-SA 4.0, via Wikimedia Commons' };
  const post = { title: 'T', slug: 'salon-no-shows', html: '<p>Body</p>', excerpt: '', status: 'publish', cover };
  await client.create(post);
  assert.equal(media.length, 1);
  assert.match(media[0].file, /^pinler-cover-[a-f0-9]{16}\.jpg$/);
  assert.deepEqual([media[0].type, media[0].bytes, media[0].alt_text, media[0].caption],
    ['image/jpeg', 'jpeg-bytes', 'An empty salon chair', 'Photo: Lena &amp; Co, CC BY-SA 4.0, via Wikimedia Commons']);
  assert.equal(posts.get(7).featured_media, 40);
  await client.update('7', { ...post, cover: { ...cover, alt: 'A salon chair by the window' } });
  assert.deepEqual([media.length, media[0].alt_text], [1, 'A salon chair by the window']);
  assert.equal(seen.filter((line) => line === 'GET /photos/chair.jpg').length, 1);
  await client.update('7', { ...post, cover: null });
  assert.equal(posts.get(7).featured_media, 40);
  const drawing = { ...post, cover: { ...cover, url: site + '/photos/drawing.svg' } };
  await assert.rejects(client.create(drawing), (error) => !error.retry && /not a JPEG, PNG or WebP file\. Choose another/.test(error.message));
  const missing = { ...post, cover: { ...cover, url: site + '/photos/missing.jpg' } };
  await assert.rejects(client.create(missing), (error) => !error.retry && /answered 404 when Pinler downloaded it/.test(error.message));
  assert.equal(media.length, 1);
});

test('a private site address is refused unless the operator allows it', async () => {
  const client = wordpressClient('http://127.0.0.1:9', { user: 'u', password: 'p' });
  await assert.rejects(client.check(), (error) => error instanceof CmsError && !error.retry && /public internet addresses/.test(error.message));
});

const ghostKey = 'a'.repeat(24) + ':' + 'b'.repeat(64);

test('Ghost tokens are signed with the secret half of the key', () => {
  assert.equal(ghostKeyValid(ghostKey), true);
  assert.equal(ghostKeyValid('abc:def'), false);
  const token = ghostToken(ghostKey, 1_800_000_000_000);
  const [header, payload, signature] = token.split('.');
  assert.deepEqual(JSON.parse(Buffer.from(header, 'base64url')), { alg: 'HS256', kid: 'a'.repeat(24), typ: 'JWT' });
  assert.deepEqual(JSON.parse(Buffer.from(payload, 'base64url')), { iat: 1_800_000_000, exp: 1_800_000_300, aud: '/admin/' });
  const expected = createHmac('sha256', Buffer.from('b'.repeat(64), 'hex')).update(header + '.' + payload).digest('base64url');
  assert.equal(signature, expected);
});

test('Ghost: check, create, update with the edit time, draft and a post that is gone', async (t) => {
  const posts = new Map();
  let version = 0;
  const site = await serve(t, ({ method, url, headers, body }, send) => {
    if (!/^Ghost [\w-]+\.[\w-]+\.[\w-]+$/.test(headers.authorization ?? '') || headers['accept-version'] !== 'v5.0') {
      return send(401, { errors: [{ message: 'Authorization failed' }] });
    }
    const path = url.pathname;
    if (path === '/ghost/api/admin/site/') return send(200, { site: { title: 'Slotwise journal' } });
    if (method === 'GET' && path === '/ghost/api/admin/posts/') return send(200, { posts: [] });
    let match = /^\/ghost\/api\/admin\/posts\/slug\/([^/]+)\/$/.exec(path);
    if (match) {
      const post = [...posts.values()].find((item) => item.slug === match[1]);
      if (!post) return send(404, { errors: [{ message: 'Post not found.' }] });
      return send(200, { posts: [{ id: post.id, url: post.url }] });
    }
    if (method === 'POST' && path === '/ghost/api/admin/posts/') {
      assert.equal(url.searchParams.get('source'), 'html');
      const post = { ...body.posts[0], id: 'g' + (posts.size + 1), url: 'https://journal.example.com/' + body.posts[0].slug + '/',
        updated_at: 'v' + version };
      posts.set(post.id, post);
      return send(201, { posts: [post] });
    }
    match = /^\/ghost\/api\/admin\/posts\/([^/]+)\/$/.exec(path);
    if (match) {
      const post = posts.get(match[1]);
      if (!post) return send(404, { errors: [{ message: 'Post not found.' }] });
      if (method === 'GET') return send(200, { posts: [{ id: post.id, updated_at: post.updated_at }] });
      if (body.posts[0].updated_at !== post.updated_at) return send(409, { errors: [{ message: 'Saving failed! Someone else is editing this post.' }] });
      version += 1;
      Object.assign(post, body.posts[0], { updated_at: 'v' + version });
      return send(200, { posts: [post] });
    }
    send(404, { errors: [{ message: 'Resource not found' }] });
  });
  const client = ghostClient(site, ghostKey, { allowPrivate: true });
  assert.deepEqual(await client.check(), { name: 'Slotwise journal', canPublish: true });
  assert.equal(await client.findBySlug('salon-no-shows'), null);
  const excerpt = 'x'.repeat(400);
  const post = { title: 'Salons & no-shows', slug: 'salon-no-shows', html: '<p>Body</p>', excerpt, status: 'publish' };
  const created = await client.create(post);
  assert.deepEqual(created, { id: 'g1', url: 'https://journal.example.com/salon-no-shows/' });
  const stored = posts.get('g1');
  assert.deepEqual([stored.title, stored.status, stored.custom_excerpt.length, stored.meta_description.length],
    ['Salons & no-shows', 'published', 300, 400]);
  assert.deepEqual(await client.findBySlug('salon-no-shows'), created);
  assert.deepEqual(await client.update('g1', { ...post, html: '<p>Edited</p>' }), created);
  assert.equal(stored.html, '<p>Edited</p>');
  assert.equal(await client.draft('g1'), true);
  assert.equal(stored.status, 'draft');
  assert.equal(await client.update('missing', post), null);
  assert.equal(await client.draft('missing'), false);
  assert.equal(stored.feature_image, undefined);

  const cover = { url: 'https://upload.wikimedia.org/thumb/Salon%20chair.jpg', alt: 'A'.repeat(250),
    credit: 'Photo: Lena & Co, CC BY-SA 4.0, via Wikimedia Commons' };
  await client.update('g1', { ...post, cover });
  assert.deepEqual([stored.feature_image, stored.feature_image_alt.length, stored.feature_image_caption],
    [cover.url, 191, 'Photo: Lena &amp; Co, CC BY-SA 4.0, via Wikimedia Commons']);
  await client.update('g1', { ...post, cover: null });
  assert.equal(stored.feature_image, cover.url);
});
