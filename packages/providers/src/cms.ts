import { createHash, createHmac } from 'node:crypto';
import { escapeHtml } from './article-html.js';
import { commonsAgent } from './commons-images.js';
import { requestPublic, type PinnedAgentOptions } from './outbound.js';

export const cmsKinds = ['wordpress', 'ghost'] as const;
export type CmsKind = typeof cmsKinds[number];
export type CmsPostStatus = 'publish' | 'draft';

export interface CmsCover {
  url: string;
  alt: string;
  credit: string;
}
// A post without a cover leaves the site's own image as it is.
export interface CmsPost {
  title: string;
  slug: string;
  html: string;
  excerpt: string;
  status: CmsPostStatus;
  cover: CmsCover | null;
}
export interface CmsSaved {
  id: string;
  url: string | null;
}
export interface CmsAccount {
  name: string;
  canPublish: boolean;
}

// A step the CMS refused or could not finish. One worth retrying leaves nothing half done on the site.
export class CmsError extends Error {
  constructor(message: string, readonly retry: boolean) {
    super(message);
  }
}

export interface CmsOptions extends PinnedAgentOptions {
  signal?: AbortSignal;
  timeoutMs?: number;
}

export interface CmsClient {
  check(): Promise<CmsAccount>;
  findBySlug(slug: string): Promise<CmsSaved | null>;
  create(post: CmsPost): Promise<CmsSaved>;
  // Null when the post is gone from the site.
  update(id: string, post: CmsPost): Promise<CmsSaved | null>;
  // False when the post is gone from the site.
  draft(id: string): Promise<boolean>;
}

interface Answer {
  status: number;
  body: unknown;
}
type Row = Record<string, unknown>;

// A site installed in a folder, such as https://example.com/blog/, keeps that folder in every route.
function routeOf(site: string, path: string) {
  let base = site;
  if (!base.endsWith('/')) base += '/';
  return new URL(path, base);
}

async function call(url: URL, init: { method: string; headers: Record<string, string>; body?: string | Uint8Array },
  options: CmsOptions, cmsName: string): Promise<Answer> {
  let answer: { status: number; text: string };
  try {
    answer = await requestPublic(url, { ...init, allowPrivate: options.allowPrivate, signal: options.signal,
      timeoutMs: options.timeoutMs ?? 20_000 });
  } catch (error) {
    if (options.signal?.aborted) throw error;
    const message = error instanceof Error ? error.message : '';
    const privateAddress = message.includes('public internet addresses');
    if (privateAddress) throw new CmsError(message, false);
    throw new CmsError(cmsName + ' at ' + url.origin + ' could not be reached.', true);
  }
  let body: unknown = null;
  try {
    body = JSON.parse(answer.text);
  } catch {
    body = null;
  }
  return { status: answer.status, body };
}

function shortened(text: string) {
  const single = text.replace(/\s+/g, ' ').trim();
  if (single.length <= 200) return single;
  return single.slice(0, 199) + '…';
}

// What an answer that is not a success means, in words the person can act on.
function refusal(answer: Answer, cmsName: string, said: string | null, what: string) {
  const { status } = answer;
  if (status === 401) {
    return new CmsError(cmsName + ' refused the saved credentials. Replace them on the connection, then send this again.', false);
  }
  if (status === 403) return new CmsError(cmsName + ' did not let this account ' + what + '.', false);
  const redirected = status >= 300 && status < 400;
  if (redirected) {
    return new CmsError(cmsName + ' answered from another address. Connect the address the site answers on, '
      + 'with https:// and the same www or not.', false);
  }
  const retry = status === 404 || status === 408 || status === 409 || status === 429 || status >= 500;
  let message = cmsName + ' answered ' + status + ' while trying to ' + what + '.';
  if (said) message += ' It said: ' + shortened(said);
  return new CmsError(message, retry);
}

function stringField(row: unknown, key: string) {
  const value = (row as Row | null)?.[key];
  if (typeof value === 'string') return value;
  if (typeof value === 'number') return String(value);
  return null;
}

function saved(row: unknown, idKey: string, urlKey: string, cmsName: string): CmsSaved {
  const id = stringField(row, idKey);
  if (!id) throw new CmsError(cmsName + ' did not return the post.', true);
  return { id, url: stringField(row, urlKey) };
}

const coverExtensions: Record<string, string> = { 'image/jpeg': 'jpg', 'image/png': 'png', 'image/webp': 'webp' };
const coverMaxBytes = 10_000_000;
const otherCover = 'Choose another cover in Pinler, then send this again.';

// One copy of each cover image in the media library, found again by this name.
function coverFileName(cover: CmsCover) {
  return 'pinler-cover-' + createHash('sha256').update(cover.url).digest('hex').slice(0, 16);
}

async function coverImage(cover: CmsCover, options: CmsOptions) {
  let answer: Awaited<ReturnType<typeof requestPublic>>;
  try {
    answer = await requestPublic(new URL(cover.url), { method: 'GET', headers: { 'user-agent': commonsAgent, accept: 'image/*' },
      allowPrivate: options.allowPrivate, signal: options.signal, timeoutMs: options.timeoutMs ?? 20_000,
      maxBytes: coverMaxBytes });
  } catch (error) {
    if (options.signal?.aborted) throw error;
    throw new CmsError('Pinler could not download the cover image.', true);
  }
  if (answer.status !== 200) {
    const busy = answer.status === 429 || answer.status >= 500;
    let message = 'The cover image answered ' + answer.status + ' when Pinler downloaded it.';
    if (!busy) message += ' ' + otherCover;
    throw new CmsError(message, busy);
  }
  const [mediaType = ''] = (answer.contentType ?? '').split(';');
  const type = mediaType.trim().toLowerCase();
  const extension = coverExtensions[type];
  if (!extension) throw new CmsError('The cover image is not a JPEG, PNG or WebP file. ' + otherCover, false);
  return { bytes: answer.bytes, type, extension };
}

// WordPress through its REST API, signed in with an application password.
export function wordpressClient(site: string, login: { user: string; password: string }, options: CmsOptions = {}): CmsClient {
  const name = 'WordPress';
  const authorization = 'Basic ' + Buffer.from(login.user + ':' + login.password).toString('base64');
  const headers = { authorization, accept: 'application/json', 'content-type': 'application/json' };
  const said = (answer: Answer) => stringField(answer.body, 'message');
  const request = (method: string, path: string, body?: unknown) => {
    const init: { method: string; headers: Record<string, string>; body?: string } = { method, headers };
    if (body !== undefined) init.body = JSON.stringify(body);
    return call(routeOf(site, 'wp-json/wp/v2/' + path), init, options, name);
  };
  const fields = (post: CmsPost, featured: number | null) => {
    const sent = { title: escapeHtml(post.title), content: post.html, excerpt: escapeHtml(post.excerpt), slug: post.slug,
      status: post.status };
    if (featured === null) return sent;
    return { ...sent, featured_media: featured };
  };
  const gone = (answer: Answer) => answer.status === 404 || answer.status === 410;
  const upload = async (cover: CmsCover, fileName: string) => {
    const image = await coverImage(cover, options);
    const uploadHeaders = { authorization, accept: 'application/json', 'content-type': image.type,
      'content-disposition': 'attachment; filename="' + fileName + '.' + image.extension + '"' };
    const answer = await call(routeOf(site, 'wp-json/wp/v2/media'), { method: 'POST', headers: uploadHeaders,
      body: image.bytes }, options, name);
    if (answer.status !== 201 && answer.status !== 200) throw refusal(answer, name, said(answer), 'upload the cover image');
    return saved(answer.body, 'id', 'source_url', name).id;
  };
  // The alt text and credit are written again each time, so a changed alt text reaches the site.
  const featuredOf = async (post: CmsPost) => {
    if (!post.cover) return null;
    const fileName = coverFileName(post.cover);
    const found = await request('GET', 'media?_fields=id&slug=' + fileName);
    if (found.status !== 200) throw refusal(found, name, said(found), 'look up the cover image');
    let id: string | null = null;
    if (Array.isArray(found.body)) id = stringField(found.body[0], 'id');
    if (!id) id = await upload(post.cover, fileName);
    const described = await request('POST', 'media/' + encodeURIComponent(id),
      { alt_text: post.cover.alt, caption: escapeHtml(post.cover.credit) });
    if (described.status !== 200) throw refusal(described, name, said(described), 'describe the cover image');
    return Number(id);
  };
  return {
    async check() {
      const answer = await request('GET', 'users/me?context=edit');
      if (answer.status === 404) {
        throw new CmsError('Pinler found no WordPress REST API at ' + routeOf(site, 'wp-json/').href + '.', false);
      }
      if (answer.status !== 200) throw refusal(answer, name, said(answer), 'read its own account');
      const capabilities = (answer.body as Row).capabilities as Row | undefined;
      const accountName = stringField(answer.body, 'name') ?? login.user;
      return { name: accountName, canPublish: capabilities?.publish_posts === true };
    },
    async findBySlug(slug) {
      const statuses = 'publish,future,draft,pending,private';
      const answer = await request('GET', 'posts?context=edit&_fields=id,link&status=' + statuses
        + '&slug=' + encodeURIComponent(slug));
      if (answer.status !== 200) throw refusal(answer, name, said(answer), 'look up the slug ' + slug);
      if (!Array.isArray(answer.body) || !answer.body[0]) return null;
      return saved(answer.body[0], 'id', 'link', name);
    },
    async create(post) {
      const answer = await request('POST', 'posts', fields(post, await featuredOf(post)));
      if (answer.status !== 201 && answer.status !== 200) throw refusal(answer, name, said(answer), 'create the post');
      return saved(answer.body, 'id', 'link', name);
    },
    async update(id, post) {
      const answer = await request('POST', 'posts/' + encodeURIComponent(id), fields(post, await featuredOf(post)));
      if (gone(answer)) return null;
      if (answer.status !== 200) throw refusal(answer, name, said(answer), 'update the post');
      return saved(answer.body, 'id', 'link', name);
    },
    async draft(id) {
      const answer = await request('POST', 'posts/' + encodeURIComponent(id), { status: 'draft' });
      if (gone(answer)) return false;
      if (answer.status !== 200) throw refusal(answer, name, said(answer), 'turn the post back into a draft');
      return true;
    },
  };
}

// Ghost keeps at most 191 characters of alt text, and reads the caption as HTML.
function ghostCover(cover: CmsCover) {
  return { feature_image: cover.url, feature_image_alt: cover.alt.slice(0, 191),
    feature_image_caption: escapeHtml(cover.credit) };
}

export function ghostKeyValid(key: string) {
  return /^[a-f0-9]{24}:[a-f0-9]{64}$/.test(key);
}

// A short-lived token for Ghost's Admin API, signed with the secret half of an Admin API key.
export function ghostToken(key: string, now = Date.now()) {
  const [id, secret] = key.split(':');
  const issuedAt = Math.floor(now / 1000);
  const encode = (value: object) => Buffer.from(JSON.stringify(value)).toString('base64url');
  const unsigned = encode({ alg: 'HS256', kid: id, typ: 'JWT' }) + '.' + encode({ iat: issuedAt, exp: issuedAt + 300, aud: '/admin/' });
  const signature = createHmac('sha256', Buffer.from(secret!, 'hex')).update(unsigned).digest('base64url');
  return unsigned + '.' + signature;
}

// Ghost through its Admin API, with the key of a custom integration.
export function ghostClient(site: string, key: string, options: CmsOptions = {}): CmsClient {
  const name = 'Ghost';
  const said = (answer: Answer) => {
    const errors = (answer.body as Row | null)?.errors;
    if (!Array.isArray(errors)) return null;
    return stringField(errors[0], 'message');
  };
  const request = (method: string, path: string, body?: unknown) => {
    const headers = { authorization: 'Ghost ' + ghostToken(key), 'accept-version': 'v5.0', accept: 'application/json',
      'content-type': 'application/json' };
    const init: { method: string; headers: Record<string, string>; body?: string } = { method, headers };
    if (body !== undefined) init.body = JSON.stringify(body);
    return call(routeOf(site, 'ghost/api/admin/' + path), init, options, name);
  };
  const firstPost = (answer: Answer) => {
    const posts = (answer.body as Row | null)?.posts;
    if (!Array.isArray(posts)) return null;
    return posts[0] ?? null;
  };
  const fields = (post: CmsPost) => {
    let status = 'draft';
    if (post.status === 'publish') status = 'published';
    const sent = { title: post.title, html: post.html, slug: post.slug, custom_excerpt: post.excerpt.slice(0, 300),
      meta_description: post.excerpt.slice(0, 500), status };
    if (!post.cover) return sent;
    return { ...sent, ...ghostCover(post.cover) };
  };
  // Ghost refuses an edit that does not name the version it changes, so each edit reads the post first.
  const editedAt = async (id: string) => {
    const answer = await request('GET', 'posts/' + encodeURIComponent(id) + '/?fields=id,updated_at');
    if (answer.status === 404) return null;
    if (answer.status !== 200) throw refusal(answer, name, said(answer), 'read the post');
    const updatedAt = stringField(firstPost(answer), 'updated_at');
    if (!updatedAt) throw new CmsError('Ghost did not return the post.', true);
    return updatedAt;
  };
  return {
    async check() {
      const site = await request('GET', 'site/');
      if (site.status === 404) throw new CmsError('Pinler found no Ghost Admin API at this address.', false);
      if (site.status !== 200) throw refusal(site, name, said(site), 'read the site');
      const title = stringField((site.body as Row).site, 'title') ?? 'Ghost';
      const posts = await request('GET', 'posts/?limit=1&fields=id');
      if (posts.status !== 200) throw refusal(posts, name, said(posts), 'read its posts');
      return { name: title, canPublish: true };
    },
    async findBySlug(slug) {
      const answer = await request('GET', 'posts/slug/' + encodeURIComponent(slug) + '/?fields=id,url');
      if (answer.status === 404) return null;
      if (answer.status !== 200) throw refusal(answer, name, said(answer), 'look up the slug ' + slug);
      return saved(firstPost(answer), 'id', 'url', name);
    },
    async create(post) {
      const answer = await request('POST', 'posts/?source=html', { posts: [fields(post)] });
      if (answer.status !== 201 && answer.status !== 200) throw refusal(answer, name, said(answer), 'create the post');
      return saved(firstPost(answer), 'id', 'url', name);
    },
    async update(id, post) {
      const updatedAt = await editedAt(id);
      if (!updatedAt) return null;
      const answer = await request('PUT', 'posts/' + encodeURIComponent(id) + '/?source=html',
        { posts: [{ ...fields(post), updated_at: updatedAt }] });
      if (answer.status === 404) return null;
      if (answer.status !== 200) throw refusal(answer, name, said(answer), 'update the post');
      return saved(firstPost(answer), 'id', 'url', name);
    },
    async draft(id) {
      const updatedAt = await editedAt(id);
      if (!updatedAt) return false;
      const answer = await request('PUT', 'posts/' + encodeURIComponent(id) + '/', { posts: [{ status: 'draft', updated_at: updatedAt }] });
      if (answer.status === 404) return false;
      if (answer.status !== 200) throw refusal(answer, name, said(answer), 'turn the post back into a draft');
      return true;
    },
  };
}
