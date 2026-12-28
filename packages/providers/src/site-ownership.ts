import { promises as dns } from 'node:dns';
import { fetchPublic } from './crawler.js';

export const ownershipName = 'pinler-site-verification';
const followedRedirects = 3;

export type OwnershipMethod = 'dns' | 'meta';

export interface OwnershipCheck {
  verified: boolean;
  method: OwnershipMethod | null;
  // Why each way of proving ownership failed, in the order they were tried.
  problems: string[];
}

type TxtResolver = (host: string) => Promise<string[][]>;
type PageReader = (url: URL, domain: string, options: { accept?: string; signal?: AbortSignal }) =>
  Promise<{ status: number; body: string; headers: { get(name: string): string | null } }>;

export interface OwnershipOptions {
  resolveTxt?: TxtResolver;
  readPage?: PageReader;
  signal?: AbortSignal;
}

export function ownershipRecord(token: string) {
  return ownershipName + '=' + token;
}

export function ownershipMetaTag(token: string) {
  return '<meta name="' + ownershipName + '" content="' + token + '">';
}

const metaTag = /<meta\b[^>]*>/gi;
const attribute = /([a-z-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/gi;

function attributesOf(tag: string) {
  const found = new Map<string, string>();
  for (const match of tag.matchAll(attribute)) {
    const value = match[2] ?? match[3] ?? match[4] ?? '';
    found.set(match[1].toLowerCase(), value.trim());
  }
  return found;
}

// The values of the page's ownership meta tags.
export function ownershipMetaValues(html: string) {
  const values: string[] = [];
  for (const [tag] of html.matchAll(metaTag)) {
    const attributes = attributesOf(tag);
    const named = attributes.get('name')?.toLowerCase() === ownershipName;
    if (named) values.push(attributes.get('content') ?? '');
  }
  return values;
}

async function dnsProblem(host: string, token: string, resolveTxt: TxtResolver) {
  let records: string[][];
  try {
    records = await resolveTxt(host);
  } catch (error) {
    const code = (error as { code?: string }).code;
    const missing = code === 'ENODATA' || code === 'ENOTFOUND';
    if (missing) return host + ' has no TXT record yet.';
    return 'DNS did not answer for ' + host + '. Try again in a few minutes.';
  }
  const values = records.map(parts => parts.join(''));
  if (values.includes(ownershipRecord(token))) return null;
  return 'The TXT records of ' + host + ' do not include ' + ownershipRecord(token) + ' yet. DNS changes can take an hour.';
}

async function homePage(host: string, readPage: PageReader, signal?: AbortSignal) {
  let address = new URL('https://' + host + '/');
  for (let hop = 0; hop <= followedRedirects; hop++) {
    const response = await readPage(address, host, { accept: 'text/html', signal });
    const location = response.headers.get('location');
    const redirected = response.status >= 300 && response.status < 400 && location !== null;
    if (!redirected) return { address, response };
    address = new URL(location, address);
  }
  throw new Error('https://' + host + '/ redirects more than ' + followedRedirects + ' times.');
}

const unknownHost = new Set(['ENOTFOUND', 'EAI_AGAIN', 'EAI_NONAME', 'ENODATA']);

function errorCode(error: unknown) {
  const code = (error as { code?: string }).code;
  if (code) return code;
  return (error as { cause?: { code?: string } }).cause?.code;
}

// Pinler's own refusals are sentences already. The network's errors mean nothing to a site owner.
function unreadablePage(host: string, error: unknown) {
  const home = 'https://' + host + '/';
  const code = errorCode(error);
  if (code !== undefined && unknownHost.has(code)) return home + ' has no address in DNS yet.';
  const name = (error as { name?: string }).name;
  if (name === 'TimeoutError') return home + ' did not answer in time. Try again in a few minutes.';
  const thrownByPinler = error instanceof Error && name === 'Error';
  if (thrownByPinler && code === undefined) return error.message;
  return 'Pinler could not connect to ' + home + '. Check that the site is online.';
}

async function metaProblem(host: string, token: string, readPage: PageReader, signal?: AbortSignal) {
  let page: Awaited<ReturnType<typeof homePage>>;
  try {
    page = await homePage(host, readPage, signal);
  } catch (error) {
    return unreadablePage(host, error);
  }
  if (page.response.status !== 200) return page.address.href + ' answered ' + page.response.status + '.';
  if (ownershipMetaValues(page.response.body).includes(token)) return null;
  return page.address.href + ' has no ' + ownershipName + ' meta tag with this project\'s token.';
}

// The site proves its owner set it up for this project with a TXT record on the host or a meta tag on its home page.
export async function checkSiteOwnership(host: string, token: string, options: OwnershipOptions = {}): Promise<OwnershipCheck> {
  const resolveTxt = options.resolveTxt ?? (name => dns.resolveTxt(name));
  const readPage = options.readPage ?? fetchPublic;
  const fromDns = await dnsProblem(host, token, resolveTxt);
  if (fromDns === null) return { verified: true, method: 'dns', problems: [] };
  const fromPage = await metaProblem(host, token, readPage, options.signal);
  if (fromPage === null) return { verified: true, method: 'meta', problems: [] };
  return { verified: false, method: null, problems: [fromDns, fromPage] };
}
