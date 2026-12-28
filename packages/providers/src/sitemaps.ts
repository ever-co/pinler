import sax from 'sax';
import { checkScope, crawler, type fetchPublic } from './crawler.js';
import { httpUrl, type Observation } from './contracts.js';

const discoveryLimits = {
  documents: 8,
  indexDepth: 2,
  entries: 100,
  robotsDeclarations: 100,
};
export type SitemapLimits = typeof discoveryLimits & { responseBytes: number };
const namespace = 'http://www.sitemaps.org/schemas/sitemap/0.9';
const skippedLocationReason = 'One or more sitemap locations were invalid or outside the project scope.';
type MapType = 'urlset' | 'sitemapindex';

// Read only <url><loc> or <sitemap><loc> in the root namespace. Extension metadata
// can also contain <loc> elements, for example image URLs, which are not pages.
function parseSitemap(xml: string, limit: number) {
  const xmlOptions = { xmlns: true, strictEntities: true };
  const parser = sax.parser(true, xmlOptions);
  let type: MapType | undefined,
    rootNamespace = '',
    depth = 0;
  let entry = false,
    collecting = false,
    location: string | null = null,
    invalid = false;
  let total = 0;
  const locations: (string | null)[] = [];
  const malformed = () => {
    throw new Error('The response is not a supported, well-formed XML sitemap.');
  };
  parser.onerror = malformed;
  parser.ondoctype = () => {
    throw new Error('Sitemaps containing a document type declaration are unsupported.');
  };
  parser.onopentag = (element) => {
    const tag = element as sax.QualifiedTag;
    depth++;
    if (depth > 64) malformed();
    if (depth === 1) {
      if (
        type ||
        (tag.local !== 'urlset' && tag.local !== 'sitemapindex') ||
        (tag.uri && tag.uri !== namespace)
      )
        malformed();
      type = tag.local as MapType;
      rootNamespace = tag.uri;
    } else if (depth === 2) {
      entry = tag.uri === rootNamespace && tag.local === (type === 'urlset' ? 'url' : 'sitemap');
      location = null;
      invalid = false;
    } else if (depth === 3 && entry && tag.uri === rootNamespace && tag.local === 'loc') {
      if (location !== null) invalid = true;
      location = '';
      collecting = true;
    } else if (collecting) invalid = true;
  };
  const text = (value: string) => {
    if (collecting && !invalid && location !== null) {
      if (location.length + value.length > 2048) invalid = true;
      else location += value;
    }
  };
  parser.ontext = text;
  parser.oncdata = text;
  parser.onclosetag = () => {
    if (depth === 3) collecting = false;
    if (depth === 2 && entry) {
      if (total < limit) locations.push(invalid ? null : location?.trim() || null);
      total++;
      entry = false;
    }
    depth--;
  };
  parser.write(xml).close();
  if (!type) throw new Error('The sitemap did not contain a urlset or sitemapindex.');
  return { type: type as MapType, locations, total };
}

export async function discoverSitemaps(
  start: URL,
  configured: URL | undefined,
  domain: string,
  client: ReturnType<typeof crawler>,
  maxPages: number,
  overrides: Partial<SitemapLimits> = {},
) {
  const sizedLimits = { ...discoveryLimits, responseBytes: maxPages > 20 ? 4_000_000 : 512_000 };
  const sitemapLimits: SitemapLimits = { ...sizedLimits, ...overrides };
  const queue: { url: URL; depth: number; source: string }[] = [];
  const seen = new Set<string>(),
    parsed = new Set<string>();
  const pages = new Map<string, string>();
  const documents: Observation[] = [];
  const reasons = new Set<string>();
  let candidates = 0,
    skippedLocations = 0,
    read = 0;
  let declaredCount: number | undefined;
  function enqueue(url: URL, depth: number, source: string) {
    if (seen.has(url.href)) return;
    if (depth > sitemapLimits.indexDepth) {
      reasons.add('Sitemap index depth limit reached.');
      return;
    }
    if (seen.size >= sitemapLimits.documents) {
      reasons.add('Sitemap document limit reached.');
      return;
    }
    seen.add(url.href);
    queue.push({ url, depth, source });
  }
  function eligible(raw: string | null): URL | undefined {
    try {
      if (!raw || raw.length > 2048) throw new Error('Invalid sitemap location.');
      const url = httpUrl(raw);
      checkScope(url, domain);
      url.hash = '';
      return url;
    } catch {
      skippedLocations++;
      reasons.add(skippedLocationReason);
    }
  }
  let source: 'configured' | 'robots.txt' | 'conventional' = configured ? 'configured' : 'robots.txt';
  if (configured) enqueue(configured, 0, source);
  else {
    try {
      const roots = await client.declaredSitemaps(start.origin);
      declaredCount = roots.length;
      if (roots.length) {
        if (roots.length > sitemapLimits.robotsDeclarations)
          reasons.add('Robots sitemap declaration limit reached.');
        for (const raw of roots.slice(0, sitemapLimits.robotsDeclarations)) {
          const url = eligible(raw);
          if (url) enqueue(url, 0, source);
        }
      } else {
        source = 'conventional';
        enqueue(new URL('/sitemap.xml', start), 0, source);
      }
    } catch {
      reasons.add('Unable to read sitemap declarations or establish crawl permissions from robots.txt.');
    }
  }
  for (let index = 0; index < queue.length; index++) {
    const item = queue[index];
    if (parsed.has(item.url.href)) continue;
    const details: Record<string, unknown> = { source: item.source, depth: item.depth };
    const record: Observation = {
      kind: 'sitemap-document',
      label: 'Sitemap document',
      url: item.url.href,
      value: null,
      details,
    };
    documents.push(record);
    try {
      const res = await client.get(item.url, {
        accept: 'application/xml,text/xml;q=0.9,*/*;q=0.1',
        byteLimit: sitemapLimits.responseBytes,
      });
      res.url.hash = '';
      details.finalUrl = res.url.href;
      details.httpStatus = res.status;
      if (res.status < 200 || res.status >= 300)
        throw new Error('Sitemap returned HTTP ' + res.status + '.');
      if (parsed.has(res.url.href)) {
        record.value = 'Already read';
        continue;
      }
      const map = parseSitemap(res.body, sitemapLimits.entries - candidates);
      parsed.add(res.url.href);
      read++;
      record.value = map.type;
      details.entriesFound = map.total;
      details.entriesConsidered = map.locations.length;
      candidates += map.locations.length;
      if (map.total > map.locations.length) reasons.add('Sitemap entry limit reached.');
      for (const raw of map.locations) {
        const url = eligible(raw);
        if (!url) continue;
        if (map.type === 'sitemapindex') enqueue(url, item.depth + 1, res.url.href);
        else if (!pages.has(url.href)) pages.set(url.href, res.url.href);
      }
      if (candidates >= sitemapLimits.entries && index < queue.length - 1) {
        reasons.add('Sitemap entry limit reached.');
        break;
      }
    } catch (error) {
      record.value = 'Unavailable';
      details.reason = error instanceof Error ? error.message : 'Sitemap could not be read.';
      reasons.add('One or more sitemap documents were unavailable.');
    }
  }
  return { source, pages, documents, read, candidates, skippedLocations, reasons, declaredCount, limits: sitemapLimits };
}

// A link hub reads as many sitemap entries as the largest audit.
const hubPages = 100;

export interface SitemapPagesOptions {
  sitemap?: URL;
  fetchResource?: typeof fetchPublic;
  signal?: AbortSignal;
}

// The pages a site lists in its sitemaps, found the way an audit finds them, robots.txt rules included. A read is
// complete when it found pages and no limit or unreadable document cut it short, so a page it does not list is no
// longer in the sitemaps.
export async function sitemapPages(domain: string, start: URL, options: SitemapPagesOptions = {}) {
  checkScope(start, domain);
  const client = crawler(domain, options.fetchResource, options.signal);
  const found = await discoverSitemaps(start, options.sitemap, domain, client, hubPages);
  const reasons = [...found.reasons];
  const cutShort = reasons.some(reason => reason !== skippedLocationReason);
  const complete = found.pages.size > 0 && !cutShort;
  return { pages: [...found.pages.keys()], reasons, read: found.read, complete };
}
