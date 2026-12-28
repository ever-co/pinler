// SPDX-License-Identifier: Apache-2.0
// What the old clients of WordPress and Ghost asked a site, and what they made of each answer.
//
// The site is made up: a server on this computer, which gives the answers of a case in their order. No request leaves
// the computer, and the sign-ins belong to nobody.
//
// Where the new code does something else on purpose, the case says so in `now`: why, what it ends with today, and in
// `asks` how many of these requests are still sent. `then` names a case that goes on where this one stopped: its last
// request follows, and this one ends like it. `instead` holds signs that are written another way in every request. The
// rest of the case stays what the old client did.
//
// The answers of the made-up site tell more of a post than the old clients read. What the new code reads in place of the
// old members, and the request it makes before a post is written, stand in `reads` and in `before`. `again` says that this
// request comes a second time, after the cover and right before the post is written.
import { createServer } from 'node:http';

const port = 43801;
const site = 'http://127.0.0.1:' + port + '/blog';
const picture = 'http://127.0.0.1:' + port + '/pictures/salon-chair.jpg';
const moment = '2026-03-02T09:00:00.000Z';
const signIns = {
  wordpress: { user: 'zoë', password: 'abcd EFGH 1234' },
  ghost: { key: 'a'.repeat(24) + ':' + 'b'.repeat(64) },
};
// Undici adds these itself, and so does the client of the new code in its own way.
const ofTheClient = new Set(['host', 'connection', 'accept-language', 'sec-fetch-mode', 'accept-encoding', 'content-length']);

const ok = (json, status = 200) => ({ status, json });
const says = (status, message) => ({ status, json: { message } });
const ghostSays = (status, message) => ({ status, json: { errors: [{ message }] } });
// Only these say that a post is not there, and a slug of Ghost free.
const wpGone = { status: 404, json: { code: 'rest_post_invalid_id', message: 'Invalid post ID.' } };
const ghostGone = { status: 404, json: { errors: [{ message: 'Post not found.', type: 'NotFoundError' }] } };
const noRoute = 'no Route matched with those values';
const closed = { failure: 'connection_closed' };
const image = (type = 'image/jpeg', bytes = 'made-up picture') => ({ status: 200, headers: { 'content-type': type }, text: bytes });
const moved = { status: 301, headers: { location: 'https://www.blog.example.com/' }, text: '' };
const page = { status: 200, headers: { 'content-type': 'text/html' }, text: '<h1>Welcome</h1>' };
const lost = { ...page, status: 404 };
// A server in front of the site answered, and not the site.
const notTheSite = (cms, step, said) => ({ why: 'Only the site can say that the post is gone. The old client believed any 404.',
  error: cms + ' answered 404 while trying to ' + step + '.' + (said ? ' It said: ' + said : ''), retry: true });
const stillLive = { why: 'The site answered with a post that is still live. The old client called it taken back.', output: 'still-live' };
const notDone = (cms) => ({ why: 'An answer without the post does not say that it was taken back. The old client believed it.',
  error: cms + ' did not return the post.', retry: true });

const goneForGood = { ...notDone('WordPress'),
  why: 'WordPress says that a post is gone with 404 and a code for it. The old client believed any 410.' };

const cover = { url: picture, alt: 'An empty "salon" chair', credit: 'Photo: Lena & Tom <CC BY-SA 4.0>' };
const post = { title: 'Cut no-shows & "late" cancels', slug: 'cut-no-shows', html: '<p>Salon no-shows cost a full slot.</p>',
  excerpt: 'Why clients <miss> appointments.', status: 'publish', cover: null };
const draft = { ...post, status: 'draft' };
const pictured = { ...post, cover };
const quoting = { ...pictured, title: 'What [gallery] does', excerpt: 'A post on [gallery].',
  html: '<p>Write <a href="https://help.example.com/?a[]=1">[gallery]</a>:</p><pre><code>[gallery ids="1,2"]</code></pre>',
  cover: { ...cover, alt: 'A post with [gallery] in it', credit: 'Photo: Lena [the author]' } };
const oddSlug = "größe & preis/100%?a=b#c'(d)*!~";

// What the caller knows of each post that is written, as the sites here describe it.
const known = { slug: 'cut-no-shows', editedAt: '2026-03-01T10:00:00.000Z' };
const reads = {
  wordpress: {
    why: 'A post is read before it is written, so that nobody writes over an edit by hand or over another post.',
    reads: { '_fields=id,link': '_fields=id,link,slug,modified_gmt,status' },
  },
  ghost: {
    why: 'An answer tells what an update needs to know: the slug of a post, its last edit and whether it is live.',
    reads: {
      'fields=id,url': 'fields=id,url,slug,status,updated_at',
      'fields=id,updated_at': 'fields=id,url,slug,status,updated_at',
    },
  },
};

const wp = (id = 7, status = 'publish') => ({ id, link: 'https://blog.example.com/blog/cut-no-shows/', slug: known.slug,
  modified_gmt: known.editedAt.replace('.000Z', ''), status });
const media = [ok([{ id: 31 }]), ok({ id: 31 })];
const uploading = (answer = image()) => [ok([]), answer, ok({ id: 32, source_url: picture }, 201), ok({ id: 32 })];

// Every status the old sentences tell apart, for one step.
const refusals = (call, input, before, say) => [
  ['the sign-in is refused', say(401, 'Unknown user.')],
  ['the step is not allowed', say(403, 'Sorry.')],
  ['the site stands at another address', moved],
  ['it is refused with a reason', say(400, ' Invalid\n\n  parameter(s): status ')],
  ['it is refused with a very long reason', say(422, 'a'.repeat(260))],
  ['it is refused without a reason', { status: 405, text: 'no JSON' }],
  ['it takes too long', say(408, 'Timeout.')],
  ['something else changed it', say(409, 'Conflict.')],
  ['it is asked too often', say(429, 'Slow down.')],
  ['the site is broken', { status: 500, json: {} }],
  ['the site is busy', say(503, 503)],
  ['the connection ends without an answer', closed],
].map(([name, answer]) => ({ name: call + ': ' + name, call, input, answers: [...before, answer] }));

const wordpress = [
  { name: 'check: an editor', call: 'check', answers: [ok({ name: 'Editor', capabilities: { publish_posts: true } })] },
  { name: 'check: a contributor without a name', call: 'check', answers: [ok({ capabilities: { publish_posts: false } })] },
  { name: 'check: an account that says nothing of its rights', call: 'check', answers: [ok({ name: 'Reader' })] },
  { name: 'check: no interface', call: 'check', answers: [says(404, 'No route.')] },
  { name: 'check: no interface at the root of a site', site: site.replace('/blog', '/'), call: 'check', answers: [says(404, 'No route.')] },
  ...refusals('check', [], [], says),
  { name: 'findBySlug: found', call: 'findBySlug', input: ['cut-no-shows'], answers: [ok([wp()])] },
  { name: 'findBySlug: found without an address', call: 'findBySlug', input: ['cut-no-shows'], answers: [ok([{ id: '7', slug: known.slug }])] },
  { name: 'findBySlug: free', call: 'findBySlug', input: ['cut-no-shows'], answers: [ok([])] },
  { name: 'findBySlug: no list', call: 'findBySlug', input: ['cut-no-shows'], answers: [page], now: {
    why: 'A page in place of the list says nothing about the slug. The old client took it as free and made a second post.',
    error: 'WordPress did not return the post.', retry: true } },
  { name: 'findBySlug: a post the account may not edit', call: 'findBySlug', input: ['cut-no-shows'],
    answers: [{ ...ok([]), headers: { 'x-wp-total': '1' } }], now: {
      why: 'WordPress counts a post it does not show. The old client took the slug as free and made a second post.',
      error: 'WordPress did not let this account look up the slug cut-no-shows.', retry: false } },
  { name: 'findBySlug: free, with the count', call: 'findBySlug', input: ['cut-no-shows'],
    answers: [{ ...ok([]), headers: { 'x-wp-total': '0' } }] },
  { name: 'findBySlug: a post without an id', call: 'findBySlug', input: ['cut-no-shows'], answers: [ok([{ link: 'x' }])] },
  { name: 'findBySlug: a slug with every kind of character', call: 'findBySlug', input: [oddSlug], answers: [ok([])] },
  { name: 'findBySlug: no such route', call: 'findBySlug', input: ['cut-no-shows'], answers: [says(404, 'No route.')] },
  ...refusals('findBySlug', ['cut-no-shows'], [], says),
  { name: 'create: a live post', call: 'create', input: [post], answers: [ok(wp(), 201)] },
  { name: 'create: a draft, answered with 200', call: 'create', input: [draft], answers: [ok(wp())] },
  { name: 'create: an answer without the post', call: 'create', input: [post], answers: [ok({}, 201)] },
  { name: 'create: a page in place of an answer', call: 'create', input: [post], answers: [page] },
  { name: 'create: an answer that never ends', call: 'create', input: [post], answers: [{ status: 201, repeat: 2_000_001 }] },
  { name: 'create: no such route', call: 'create', input: [post], answers: [says(404, 'No route.')] },
  ...refusals('create', [post], [], says),
  { name: 'create: a cover that is there already', call: 'create', input: [pictured], answers: [...media, ok(wp(), 201)] },
  { name: 'create: a page in place of the media', call: 'create', input: [pictured], now: {
    why: 'A page in place of the list says nothing about the copy. The old client copied the picture again at every attempt.',
    asks: 1, error: 'WordPress did not return the post.', retry: true },
    answers: [page, ...uploading().slice(1), ok(wp(), 201)] },
  { name: 'create: a cover copied to the site', call: 'create', input: [pictured], answers: [...uploading(), ok(wp(), 201)] },
  { name: 'create: a PNG cover', call: 'create', input: [pictured], answers: [...uploading(image('Image/PNG ; charset=binary')), ok(wp(), 201)] },
  { name: 'create: a WebP cover', call: 'create', input: [pictured], answers: [...uploading(image('image/webp')), ok(wp(), 201)] },
  { name: 'create: a cover that is a drawing', call: 'create', input: [pictured], answers: [ok([]), image('image/svg+xml')] },
  { name: 'create: a cover without a type', call: 'create', input: [pictured], answers: [ok([]), { status: 200, text: 'x' }] },
  { name: 'create: a cover that is gone', call: 'create', input: [pictured], answers: [ok([]), { status: 404, text: '' }] },
  { name: 'create: a cover that moved', call: 'create', input: [pictured], answers: [ok([]), moved] },
  { name: 'create: a cover asked for too often', call: 'create', input: [pictured], answers: [ok([]), { status: 429, text: '' }] },
  { name: 'create: a cover on a broken site', call: 'create', input: [pictured], answers: [ok([]), { status: 502, text: '' }] },
  { name: 'create: a cover without an answer', call: 'create', input: [pictured], answers: [ok([]), closed] },
  { name: 'create: a cover that is too large', call: 'create', input: [pictured],
    answers: [ok([]), { status: 200, headers: { 'content-type': 'image/jpeg' }, repeat: 10_000_001 }] },
  { name: 'create: the media are not shown', call: 'create', input: [pictured], answers: [says(403, 'Sorry.')] },
  { name: 'create: the media are busy', call: 'create', input: [pictured], answers: [says(500, 'Down.')] },
  { name: 'create: the media are not answered', call: 'create', input: [pictured], answers: [closed] },
  { name: 'create: the copy is refused', call: 'create', input: [pictured], answers: [ok([]), image(), says(413, 'Too large.')] },
  { name: 'create: the copy is not answered', call: 'create', input: [pictured], answers: [ok([]), image(), closed] },
  { name: 'create: the copy has no id', call: 'create', input: [pictured], answers: [ok([]), image(), ok({}, 201)] },
  { name: 'create: the cover cannot be described', call: 'create', input: [pictured], answers: [media[0], says(500, 'Down.')] },
  { name: 'create: the copy belongs to another account', call: 'create', input: [pictured], answers: [media[0], says(403, 'Sorry.')],
    now: { why: 'The post can show the picture all the same. The old client never sent an article with this cover again.',
      then: 'create: a cover that is there already' } },
  { name: 'create: words in square brackets', call: 'create', input: [quoting], answers: [...media, ok(wp(), 201)],
    now: { why: 'WordPress runs such words as a shortcode. The old client sent them bare, and the site ran what the article quotes.',
      instead: { '[': '&#91;' } } },
  { name: 'update: a live post', call: 'update', input: ['7', post], answers: [ok(wp())] },
  { name: 'update: with a cover', call: 'update', input: ['7', pictured], answers: [...media, ok(wp())] },
  { name: 'update: an odd id', call: 'update', input: ['7/8?', draft], answers: [ok(wp('7/8?'))] },
  { name: 'update: gone', call: 'update', input: ['7', post], answers: [wpGone] },
  { name: 'update: gone for good', call: 'update', input: ['7', post], answers: [says(410, 'Trashed.')], now: goneForGood },
  { name: 'update: a 404 of a gateway, in JSON', call: 'update', input: ['7', post], answers: [says(404, noRoute)],
    now: notTheSite('WordPress', 'update the post', noRoute) },
  { name: 'update: a 404 that is not of the site', call: 'update', input: ['7', post], answers: [lost],
    now: notTheSite('WordPress', 'update the post') },
  { name: 'update: a site that lost its route', call: 'update', input: ['7', post],
    answers: [ok({ code: 'rest_no_route', message: 'No route.' }, 404)],
    now: { why: 'A missing route says nothing of the post. The old client took the post as gone and made a second one.',
      error: 'WordPress answered 404 while trying to update the post. It said: No route.', retry: true } },
  { name: 'update: an answer without the post', call: 'update', input: ['7', post], answers: [ok({})] },
  ...refusals('update', ['7', post], [], says),
  { name: 'draft: taken back', call: 'draft', input: ['7'], answers: [ok(wp(7, 'draft'))] },
  { name: 'draft: the site keeps it live', call: 'draft', input: ['7'], answers: [ok(wp())], now: stillLive },
  { name: 'draft: gone', call: 'draft', input: ['7'], answers: [wpGone] },
  { name: 'draft: gone for good', call: 'draft', input: ['7'], answers: [says(410, 'Trashed.')], now: goneForGood },
  { name: 'draft: a 404 of a gateway, in JSON', call: 'draft', input: ['7'], answers: [says(404, noRoute)],
    now: notTheSite('WordPress', 'turn the post back into a draft', noRoute) },
  { name: 'draft: a 404 that is not of the site', call: 'draft', input: ['7'], answers: [lost],
    now: notTheSite('WordPress', 'turn the post back into a draft') },
  { name: 'draft: gone for good, and not said by the site', call: 'draft', input: ['7'], answers: [{ ...lost, status: 410 }],
    now: { ...notDone('WordPress'), why: 'Only the site can say that the post is gone. The old client believed any 410.' } },
  { name: 'draft: a page in place of an answer', call: 'draft', input: ['7'], answers: [page], now: notDone('WordPress') },
  ...refusals('draft', ['7'], [], says),
];

const ghostPost = (id = '65f0c0ffee', status = 'published') => ok({ posts: [{ id, url: 'https://blog.example.com/blog/cut-no-shows/',
  slug: known.slug, status, updated_at: known.editedAt }] });
const edited = ghostPost();
const long = { ...pictured, excerpt: 'e'.repeat(700), cover: { ...cover, alt: 'b'.repeat(400) } };

const ghost = [
  { name: 'check: a site', call: 'check', answers: [ok({ site: { title: 'Salon notes' } }), ok({ posts: [] })] },
  { name: 'check: a site without a title', call: 'check', answers: [ok({ site: {} }), ok({ posts: [] })] },
  { name: 'check: no interface', call: 'check', answers: [ghostSays(404, 'Not found.')] },
  ...refusals('check', [], [], ghostSays),
  ...refusals('check', [], [ok({ site: { title: 'Salon notes' } })], ghostSays).map((one) => ({ ...one, name: 'the posts, ' + one.name })),
  { name: 'findBySlug: found', call: 'findBySlug', input: ['cut-no-shows'], answers: [ghostPost()] },
  { name: 'findBySlug: free', call: 'findBySlug', input: ['cut-no-shows'], answers: [ghostGone] },
  { name: 'findBySlug: a 404 that is not of the site', call: 'findBySlug', input: ['cut-no-shows'], answers: [lost],
    now: { ...notTheSite('Ghost', 'look up the slug cut-no-shows'),
      why: 'Only the site can say that the slug is free. The old client believed any 404 and made a second post.' } },
  { name: 'findBySlug: a 404 of a gateway, in JSON', call: 'findBySlug', input: ['cut-no-shows'], answers: [ghostSays(404, noRoute)],
    now: { ...notTheSite('Ghost', 'look up the slug cut-no-shows', noRoute),
      why: 'An error in JSON is not always one of Ghost. The old client believed any 404 and made a second post.' } },
  { name: 'findBySlug: an answer without the post', call: 'findBySlug', input: ['cut-no-shows'], answers: [ok({ posts: [] })] },
  { name: 'findBySlug: a slug with every kind of character', call: 'findBySlug', input: [oddSlug], answers: [ghostGone] },
  ...refusals('findBySlug', ['cut-no-shows'], [], ghostSays),
  { name: 'create: a live post', call: 'create', input: [post], answers: [{ ...ghostPost(), status: 201 }] },
  { name: 'create: a draft, answered with 200', call: 'create', input: [draft], answers: [ghostPost()] },
  { name: 'create: with a cover', call: 'create', input: [pictured], answers: [{ ...ghostPost(), status: 201 }] },
  { name: 'create: texts that are too long', call: 'create', input: [long], answers: [{ ...ghostPost(), status: 201 }] },
  { name: 'create: an answer without the post', call: 'create', input: [post], answers: [ok({ posts: [] }, 201)] },
  { name: 'create: a page in place of an answer', call: 'create', input: [post], answers: [page] },
  { name: 'create: an answer that never ends', call: 'create', input: [post], answers: [{ status: 201, repeat: 2_000_001 }] },
  { name: 'create: no such route', call: 'create', input: [post], answers: [ghostSays(404, 'Not found.')] },
  ...refusals('create', [post], [], ghostSays),
  { name: 'update: a live post', call: 'update', input: ['65f0c0ffee', post], answers: [edited, ghostPost()] },
  { name: 'update: with a cover', call: 'update', input: ['65f0c0ffee', pictured], answers: [edited, ghostPost()] },
  { name: 'update: an odd id', call: 'update', input: ['7/8?', draft], answers: [edited, ghostPost('7/8?')] },
  { name: 'update: gone', call: 'update', input: ['65f0c0ffee', post], answers: [ghostGone] },
  { name: 'update: gone between the two requests', call: 'update', input: ['65f0c0ffee', post], answers: [edited, ghostGone] },
  { name: 'update: a 404 that is not of the site', call: 'update', input: ['65f0c0ffee', post], answers: [lost],
    now: notTheSite('Ghost', 'read the post') },
  { name: 'update: gone for good is a refusal', call: 'update', input: ['65f0c0ffee', post], answers: [edited, ghostSays(410, 'Gone.')] },
  { name: 'update: no time of the last edit', call: 'update', input: ['65f0c0ffee', post], answers: [ok({ posts: [{ id: '65f0c0ffee', slug: known.slug }] })] },
  { name: 'update: an answer without the post', call: 'update', input: ['65f0c0ffee', post], answers: [edited, ok({ posts: [{}] })] },
  ...refusals('update', ['65f0c0ffee', post], [edited], ghostSays),
  ...refusals('update', ['65f0c0ffee', post], [], ghostSays).map((one) => ({ ...one, name: 'the read, ' + one.name })),
  { name: 'draft: taken back', call: 'draft', input: ['65f0c0ffee'], answers: [edited, ghostPost('65f0c0ffee', 'draft')] },
  { name: 'draft: the site keeps it live', call: 'draft', input: ['65f0c0ffee'], answers: [edited, ghostPost()], now: stillLive },
  { name: 'draft: gone', call: 'draft', input: ['65f0c0ffee'], answers: [ghostGone] },
  { name: 'draft: gone between the two requests', call: 'draft', input: ['65f0c0ffee'], answers: [edited, ghostGone] },
  { name: 'draft: a 404 that is not of the site', call: 'draft', input: ['65f0c0ffee'], answers: [edited, lost],
    now: notTheSite('Ghost', 'turn the post back into a draft') },
  { name: 'draft: a page in place of an answer', call: 'draft', input: ['65f0c0ffee'], answers: [edited, page], now: notDone('Ghost') },
  ...refusals('draft', ['65f0c0ffee'], [edited], ghostSays),
];

const isPrivate = { name: 'check: the site is in a private network', call: 'check', answers: [], isPrivate: true };

const decoded = (text, form) => {
  const plain = Buffer.from(text, form).toString('utf8');
  if (Buffer.from(plain).toString(form) !== text) throw new Error('This is not written as ' + form + ': ' + plain);
  return plain;
};

// The sign-in as it was before it was packed, so nobody takes the recording for a real one.
function unpacked(authorization) {
  const [scheme, packed] = authorization.split(' ');
  if (scheme === 'Basic') return { scheme, text: decoded(packed, 'base64') };
  const [head, claims, signature] = packed.split('.');
  return { scheme, head: decoded(head, 'base64url'), claims: decoded(claims, 'base64url'), signature };
}

const textual = (type) => (type ?? '').startsWith('application/json');

async function asked(incoming) {
  const chunks = [];
  for await (const chunk of incoming) chunks.push(chunk);
  const headers = Object.fromEntries(Object.entries(incoming.headers).filter(([name]) => !ofTheClient.has(name)).sort());
  const { authorization, ...others } = headers;
  const request = { method: incoming.method, url: 'http://' + incoming.headers.host + incoming.url, headers: others };
  if (authorization) request.signIn = unpacked(authorization);
  const body = Buffer.concat(chunks);
  if (body.length) Object.assign(request, textual(others['content-type']) ? { body: body.toString('utf8') } : { base64: body.toString('base64') });
  return request;
}

function respond(outgoing, answer) {
  if (answer.failure) return outgoing.destroy();
  const { json, headers = {}, repeat } = answer;
  let text = answer.text ?? '';
  if (repeat) text = 'a'.repeat(repeat);
  if (json !== undefined) text = JSON.stringify(json);
  const type = json === undefined ? {} : { 'content-type': 'application/json' };
  outgoing.writeHead(answer.status, { ...type, ...headers });
  return outgoing.end(text);
}

// The old client of WordPress wrote a post without looking at it first.
function lookedAt(one) {
  const cover = one.call === 'update' && one.input[1].cover;
  return { ...one, before: before(one), ...(cover ? { again: true } : {}) };
}

function before(one) {
  const { headers, signIn } = one.exchanges[0].request;
  const url = one.site + '/wp-json/wp/v2/posts/' + encodeURIComponent(one.input[0]) + '?context=edit&'
    + reads.wordpress.reads['_fields=id,link'];
  return { request: { method: 'GET', url, headers, signIn }, answer: ok(wp()) };
}

// What a case with `then` ends with, from the case it names, and the requests of one with `instead`.
function settled(one, all) {
  if (one.now?.instead) {
    const { instead, ...now } = one.now;
    const written = (body) => Object.entries(instead).reduce((text, [sign, other]) => text.replaceAll(sign, other), body);
    const exchanges = one.exchanges.map(({ request, answer }) =>
      ({ request: request.body ? { ...request, body: written(request.body) } : request, answer }));
    return { ...one, now: { ...now, asks: 0, output: one.output, exchanges } };
  }
  if (!one.now?.then) return one;
  const { then, ...now } = one.now;
  const { output, exchanges } = all.find(({ name }) => name === then);
  return { ...one, now: { ...now, output, exchanges: exchanges.slice(-1) } };
}

export default async function generate({ old, file, during }) {
  const { wordpressClient, ghostClient, CmsError, ghostKeyValid } = await old('packages/providers/dist/cms.js');
  let exchanges = [];
  let left = [];
  const server = createServer(async (incoming, outgoing) => {
    const request = await asked(incoming);
    const answer = left.shift() ?? { status: 599, text: 'The case has no answer left.' };
    exchanges.push({ request, answer });
    respond(outgoing, answer);
  });
  await new Promise((resolve) => server.listen(port, '127.0.0.1', resolve));

  const clients = {
    wordpress: (at, options) => wordpressClient(at, signIns.wordpress, options),
    ghost: (at, options) => ghostClient(at, signIns.ghost.key, options),
  };
  const run = async (cms, one) => {
    exchanges = [];
    left = [...one.answers];
    const { name, call, input = [] } = one;
    const at = one.site ?? site;
    const client = clients[cms](at, { allowPrivate: !one.isPrivate });
    const kept = { name, site: at, call, input };
    if (one.isPrivate) kept.isPrivate = true;
    if (one.now) kept.now = one.now;
    try {
      kept.output = await client[call](...input);
    } catch (error) {
      if (!(error instanceof CmsError)) throw new Error(cms + ', ' + name, { cause: error });
      Object.assign(kept, { error: error.message, retry: error.retry });
    }
    const unused = left.length > 0 || exchanges.some(({ answer }) => answer.status === 599);
    if (unused) throw new Error(cms + ', ' + name + ': the answers do not fit the requests: ' + JSON.stringify({ ...kept, exchanges, left }));
    return { ...kept, exchanges };
  };
  try {
    for (const [cms, cases] of Object.entries({ wordpress, ghost })) {
      const done = [];
      for (const one of [...cases, isPrivate]) done.push(await during({ moment }, () => run(cms, one)));
      const writes = ({ call }) => cms === 'wordpress' && (call === 'update' || call === 'draft');
      const lines = done.map((one) => JSON.stringify(writes(one) ? lookedAt(one) : settled(one, done)));
      file(cms + '.json', '{\n"from": ["packages/providers/src/cms.ts"],\n"moment": ' + JSON.stringify(moment) + ',\n"signIn": '
        + JSON.stringify(signIns[cms]) + ',\n"known": ' + JSON.stringify(known) + ',\n"now": ' + JSON.stringify(reads[cms])
        + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n');
    }
  } finally {
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
  }
  const keys = [signIns.ghost.key, signIns.ghost.key.toUpperCase(), 'a'.repeat(24), 'a'.repeat(24) + ':' + 'b'.repeat(63),
    'a'.repeat(24) + ':' + 'g'.repeat(64), ' ' + signIns.ghost.key, signIns.ghost.key + '\n', '', ':'];
  file('ghost-keys.json', JSON.stringify(keys.map((key) => ({ key, valid: ghostKeyValid(key) })), null, 2) + '\n');
}
