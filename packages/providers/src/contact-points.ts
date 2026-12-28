import { load, type CheerioAPI } from 'cheerio';
import { separateBlocks } from './page-text.js';

export type ContactKind = 'email' | 'author' | 'author-page' | 'contact-page';

// A way to reach whoever runs a page, as the page itself shows it. Nothing is guessed or verified.
export interface ContactPoint {
  kind: ContactKind;
  // An e-mail address, a person's name or a page address.
  value: string;
  // The link text or the name written next to an address, when it says more than the value.
  label: string | null;
  // The page it was found on.
  page: string;
  // A shared mailbox such as editor@ rather than one person's address. Always false for other kinds.
  role: boolean;
}

// Twenty contact points at most, with room kept for each kind, so a page listing many authors still gives its
// addresses and its contact page.
const kindLimits: Record<ContactKind, number> = { author: 3, 'author-page': 3, 'contact-page': 1, email: 13 };
const maxNameLength = 80;
const leftOut = 'script, style, noscript, template, svg';
const roleMailboxes = new Set(['admin', 'ads', 'advertise', 'advertising', 'contact', 'contacts', 'content', 'editor',
  'editorial', 'editors', 'enquiries', 'enquiry', 'feedback', 'general', 'hello', 'help', 'hi', 'info', 'inquiries',
  'mail', 'marketing', 'media', 'news', 'newsroom', 'office', 'partners', 'partnerships', 'pr', 'press', 'sales',
  'studio', 'submissions', 'support', 'team', 'tips', 'webmaster', 'write', 'writers']);
const noReply = /^no-?reply/;
const addressShape = /^[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}$/i;
const addressInText = /[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}/gi;
// Image names such as logo@2x.png look like addresses.
const fileEnding = /\.(?:png|jpe?g|gif|svg|webp|avif|css|js)$/i;
const contactWords = /contact|kontakt|contacto|contatti|write-for-us|write for us|get in touch|submit a tip|pitch us/i;
const contactPath = /contact|kontakt/i;
const pageTypes = /(?:article|page|blogposting|report)$/i;

function compact(value: string) {
  return value.replace(/\s+/g, ' ').trim();
}

function bareHost(hostname: string) {
  return hostname.toLowerCase().replace(/^www\./, '');
}

export function isRoleAddress(address: string) {
  const local = address.toLowerCase().split('@')[0]!.split('+')[0]!;
  return roleMailboxes.has(local);
}

function usableAddress(candidate: string) {
  const address = candidate.trim().toLowerCase();
  if (!addressShape.test(address)) return null;
  if (fileEnding.test(address)) return null;
  if (noReply.test(address)) return null;
  return address;
}

function mailtoAddress(href: string) {
  const target = href.slice('mailto:'.length).split('?')[0]!.split(',')[0]!;
  let decoded = target;
  try {
    decoded = decodeURIComponent(target);
  } catch {
    return null;
  }
  return usableAddress(decoded);
}

function personName(candidate: unknown) {
  if (typeof candidate !== 'string') return null;
  const name = compact(candidate);
  const tooShort = name.length < 2;
  const tooLong = name.length > maxNameLength;
  if (tooShort || tooLong) return null;
  const looksLikeAddress = name.includes('@') || /^https?:/i.test(name);
  if (looksLikeAddress) return null;
  return name;
}

function webAddress(candidate: unknown, base: string) {
  if (typeof candidate !== 'string') return null;
  const url = URL.parse(candidate.trim(), base);
  if (!url) return null;
  const web = url.protocol === 'https:' || url.protocol === 'http:';
  if (!web) return null;
  url.hash = '';
  return url.href;
}

class Found {
  readonly points: ContactPoint[] = [];
  private readonly seen = new Set<string>();

  constructor(private readonly page: string) {}

  add(kind: ContactKind, value: string | null, label: string | null = null) {
    if (!value) return;
    const key = kind + ' ' + value.toLowerCase();
    if (this.seen.has(key)) return;
    const sameKind = this.points.filter(point => point.kind === kind).length;
    if (sameKind >= kindLimits[kind]) return;
    this.seen.add(key);
    let shownLabel = label;
    if (shownLabel && shownLabel.toLowerCase() === value.toLowerCase()) shownLabel = null;
    const role = kind === 'email' && isRoleAddress(value);
    this.points.push({ kind, value, label: shownLabel, page: this.page, role });
  }
}

function mailtoLinks(page: CheerioAPI, found: Found) {
  page('a[href]').each((_, element) => {
    const link = page(element);
    const href = link.attr('href')!.trim();
    if (!/^mailto:/i.test(href)) return;
    found.add('email', mailtoAddress(href), personName(link.text()));
  });
}

function writtenAddresses(page: CheerioAPI, found: Found) {
  separateBlocks(page);
  const text = page('body').text();
  for (const match of text.matchAll(addressInText)) found.add('email', usableAddress(match[0]));
}

function nodeTypes(node: Record<string, unknown>) {
  const type = node['@type'];
  const list = Array.isArray(type) ? type : [type];
  return list.filter((item): item is string => typeof item === 'string');
}

// The page's own node: one at the top of a block or of its graph, or an article or a page nested in one. A review or
// a product inside a list page is not, so its author is not the page's author.
function pageNode(node: Record<string, unknown>, topLevel: boolean) {
  if (topLevel) return true;
  return nodeTypes(node).some(type => pageTypes.test(type));
}

// An author is a name, an object with a name and an address, or a list of either.
function nodeAuthors(node: Record<string, unknown>, found: Found, base: string) {
  const authors = node['author'] ?? node['creator'];
  const list = Array.isArray(authors) ? authors : [authors];
  for (const author of list) {
    if (typeof author === 'string') {
      found.add('author', personName(author));
      continue;
    }
    if (!author || typeof author !== 'object') continue;
    const person = author as Record<string, unknown>;
    found.add('author', personName(person['name']));
    found.add('author-page', webAddress(person['url'], base));
  }
}

// The authors JSON-LD gives for the page itself.
function structuredAuthors(value: unknown, found: Found, base: string, depth = 0, topLevel = true) {
  if (depth > 6) return;
  if (!value || typeof value !== 'object') return;
  if (Array.isArray(value)) {
    for (const item of value) structuredAuthors(item, found, base, depth + 1, topLevel);
    return;
  }
  const node = value as Record<string, unknown>;
  if (pageNode(node, topLevel)) nodeAuthors(node, found, base);
  for (const [key, child] of Object.entries(node)) {
    if (key === 'author' || key === 'creator') continue;
    const graph = key === '@graph';
    structuredAuthors(child, found, base, depth + 1, graph);
  }
}

function linkedData(page: CheerioAPI, found: Found, base: string) {
  page('script').each((_, element) => {
    const script = page(element);
    const type = script.attr('type')?.split(';')[0]!.trim().toLowerCase();
    if (type !== 'application/ld+json') return;
    try {
      structuredAuthors(JSON.parse(script.text()), found, base);
    } catch {
      // A broken block says nothing about the author.
    }
  });
}

function bylines(page: CheerioAPI, found: Found, base: string) {
  page('meta[name="author" i]').each((_, element) => {
    found.add('author', personName(page(element).attr('content')));
  });
  page('a[rel~="author"]').each((_, element) => {
    const link = page(element);
    found.add('author', personName(link.text()));
    found.add('author-page', webAddress(link.attr('href'), base));
  });
  page('[itemprop="author"]').each((_, element) => {
    const block = page(element);
    const named = block.find('[itemprop="name"]').first();
    let name = block.text();
    if (named.length) name = named.attr('content') ?? named.text();
    found.add('author', personName(name));
  });
}

// One contact page of the same site, a link whose address or text says contact.
function contactLink(page: CheerioAPI, pageUrl: string) {
  const host = bareHost(new URL(pageUrl).hostname);
  const candidates: string[] = [];
  page('a[href]').each((_, element) => {
    const link = page(element);
    const address = webAddress(link.attr('href'), pageUrl);
    if (!address) return;
    const url = new URL(address);
    if (bareHost(url.hostname) !== host) return;
    const named = contactWords.test(url.pathname) || contactWords.test(compact(link.text()));
    if (named) candidates.push(address);
  });
  const contactNamed = candidates.find(address => contactPath.test(new URL(address).pathname));
  const chosen = contactNamed ?? candidates[0] ?? null;
  if (chosen === pageUrl) return null;
  return chosen;
}

// The contact points a page shows: addresses from mailto links and its text, its author from the byline and
// structured data, and a contact page of the same site.
export function contactPoints(html: string, pageUrl: string): ContactPoint[] {
  const page = load(html);
  const found = new Found(pageUrl);
  linkedData(page, found, pageUrl);
  bylines(page, found, pageUrl);
  found.add('contact-page', contactLink(page, pageUrl));
  page(leftOut).remove();
  mailtoLinks(page, found);
  writtenAddresses(page, found);
  return found.points;
}
