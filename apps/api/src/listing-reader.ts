import { Injectable } from '@nestjs/common';
import { fetchPublic } from '@ever-pinler/providers';
import { standInPages } from './page-stand-in.js';
import { onSite, siteHost } from './submission-handoff.js';

export interface ProductLink {
  href: string;
  rel: string[];
}

export interface ListingPage {
  state: 'found' | 'gone' | 'unreadable';
  mentions: boolean;
  // The page's first link to one of the addresses asked for, or null when it has none. Absent when none was asked for.
  link?: ProductLink | null;
  // Whether the page lets search engines index it. Read with the link.
  indexable?: boolean;
}

export interface ReadPage {
  state: 'found' | 'gone' | 'unreadable';
  // The address the page was read from, after any redirects on the same site.
  url: string;
  body: string;
  // The X-Robots-Tag header of a found page.
  robots?: string | null;
}

interface PageAnswer {
  status: number;
  body: string;
  headers: { get(name: string): string | null };
}
type PageRead = (url: URL, domain: string) => Promise<PageAnswer>;

const maxRedirects = 3;

// Anywhere but tests and the local bench a page is read only from public internet addresses, with the connection
// pinned to the address that was checked.
function pageRead(): PageRead {
  return standInPages('PINLER_LISTING_FETCH_ORIGIN') ?? fetchPublic;
}

function resolved(location: string, base: string) {
  try {
    return new URL(location, base).toString();
  } catch {
    return null;
  }
}

function redirected(answer: PageAnswer) {
  const moved = answer.status >= 300 && answer.status < 400;
  if (!moved) return null;
  return answer.headers.get('location');
}

function escaped(term: string) {
  return term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

// A term counts only as a whole name or address, so acme/pg is not found inside acme/pg-bridge.
function mentioned(text: string, term: string) {
  const before = '(?<![a-z0-9_-])';
  const after = '(?![a-z0-9_-]|\\.[a-z0-9])';
  return new RegExp(before + escaped(term.toLowerCase()) + after).test(text);
}

// Hosts that serve many products, where only the path names this one.
const sharedHosts = ['github.com', 'gitlab.com', 'bitbucket.org', 'codeberg.org', 'npmjs.com', 'pypi.org', 'huggingface.co'];

// A website counts by its host, since a listing may link any of its pages. A shared host shows on almost every page,
// so a website there counts with its path, and not at all without one.
function websiteAddress(url: string) {
  const parsed = new URL(url);
  const host = parsed.hostname.replace(/^www\./, '');
  if (!sharedHosts.includes(host)) return host;
  const path = parsed.pathname.replace(/\/+$/, '');
  if (!path) return null;
  return host + path;
}

function attribute(tag: string, name: string) {
  const pattern = new RegExp('\\s' + name + '\\s*=\\s*(?:"([^"]*)"|\'([^\']*)\'|([^\\s>]+))', 'i');
  const match = pattern.exec(tag);
  if (!match) return null;
  return match[1] ?? match[2] ?? match[3] ?? null;
}

// A link points at an address when it leads to that host, or to that repository or a page inside it.
function pointsAt(href: string, addresses: string[]) {
  let target: URL;
  try {
    target = new URL(href);
  } catch {
    return false;
  }
  const host = target.hostname.replace(/^www\./, '');
  const place = (host + target.pathname).toLowerCase().replace(/\/+$/, '');
  return addresses.some(address => {
    const wanted = address.toLowerCase();
    const inside = place.startsWith(wanted + '/');
    return place === wanted || inside;
  });
}

// The first link on the page to the product's website or repository, with the rel words that tell search engines
// whether to follow it.
export function productLink(html: string, addresses: string[]): ProductLink | null {
  for (const [tag] of html.matchAll(/<a\b[^>]*>/gi)) {
    const href = attribute(tag, 'href');
    if (!href) continue;
    if (!pointsAt(href, addresses)) continue;
    const words = attribute(tag, 'rel') ?? '';
    const rel = words.toLowerCase().split(/\s+/).filter(Boolean);
    return { href, rel };
  }
  return null;
}

const crawlers = ['robots', 'googlebot', 'bingbot'];
const blocking = (directive: string) => ['noindex', 'none'].includes(directive.trim());

// A header directive may name the crawler it is for, as in "googlebot: noindex". One for another crawler is skipped.
function headerDirectiveBlocks(part: string) {
  const colon = part.indexOf(':');
  if (colon === -1) return blocking(part);
  const crawler = part.slice(0, colon).trim();
  if (!crawlers.includes(crawler)) return false;
  return blocking(part.slice(colon + 1));
}

function metaBlocks(html: string) {
  for (const [tag] of html.matchAll(/<meta\b[^>]*>/gi)) {
    const name = (attribute(tag, 'name') ?? '').toLowerCase();
    if (!crawlers.includes(name)) continue;
    const content = (attribute(tag, 'content') ?? '').toLowerCase();
    if (content.split(',').some(blocking)) return true;
  }
  return false;
}

// A page asks search engines to leave it out of their results through its robots meta tags or X-Robots-Tag header.
export function indexable(html: string, robotsHeader: string | null) {
  const directives = (robotsHeader ?? '').toLowerCase().split(',');
  if (directives.some(headerDirectiveBlocks)) return false;
  return !metaBlocks(html);
}

// The addresses a page shows when it lists the product: its website and its repository.
export function productAddresses(profile: { websiteUrl: string | null; repositoryUrl: string | null }) {
  const terms: string[] = [];
  if (profile.websiteUrl) {
    const website = websiteAddress(profile.websiteUrl);
    if (website) terms.push(website);
  }
  if (profile.repositoryUrl) terms.push(profile.repositoryUrl.replace(/^https:\/\//, ''));
  return terms;
}

function decoded(url: string) {
  try {
    return decodeURIComponent(url);
  } catch {
    return url;
  }
}

// A results page repeats its query, so a term the query carries proves nothing about the results.
export function unqueried(terms: string[], searchUrl: string) {
  const query = decoded(searchUrl).toLowerCase();
  return terms.filter(term => !query.includes(term.toLowerCase()));
}

// Every call is a GET on the destination's own site. A redirect to another site ends the read, so a recorded address
// can never make the server fetch somewhere else.
@Injectable()
export class ListingReader {
  async document(url: string, site: string): Promise<ReadPage> {
    const unreadable: ReadPage = { state: 'unreadable', url, body: '' };
    const domain = siteHost(site);
    if (!domain) return unreadable;
    const read = pageRead();
    let address = url;
    for (let hop = 0; hop <= maxRedirects; hop += 1) {
      if (!onSite(address, site)) return unreadable;
      let answer: PageAnswer;
      try {
        answer = await read(new URL(address), domain);
      } catch {
        return unreadable;
      }
      const location = redirected(answer);
      if (location) {
        const next = resolved(location, address);
        if (!next) return unreadable;
        address = next;
        continue;
      }
      if (answer.status === 404 || answer.status === 410) return { state: 'gone', url: address, body: '' };
      const ok = answer.status >= 200 && answer.status < 300;
      if (!ok) return unreadable;
      return { state: 'found', url: address, body: answer.body, robots: answer.headers.get('x-robots-tag') };
    }
    return unreadable;
  }

  async page(url: string, site: string, terms: string[], addresses: string[] = []): Promise<ListingPage> {
    const read = await this.document(url, site);
    if (read.state !== 'found') return { state: read.state, mentions: false };
    const text = read.body.toLowerCase();
    const mentions = terms.some(term => mentioned(text, term));
    const found: ListingPage = { state: 'found', mentions };
    if (!addresses.length) return found;
    found.link = productLink(read.body, addresses);
    found.indexable = indexable(read.body, read.robots ?? null);
    return found;
  }
}
