import type { LookupAddress } from 'node:dns';
import { setTimeout as wait } from 'node:timers/promises';
import { fetch } from 'undici';
import robotsParser from 'robots-parser';
import { httpUrl, matchesHost } from './contracts.js';
import { pinnedAgent, userAgent } from './outbound.js';

export const crawlerToken = 'EverPinler';
export const crawlerUserAgent = userAgent;
const maxBytes = 2_000_000;
const outOfScope = 'The crawl is limited to public pages on the project domain.';
// Thrown when a redirect leaves the crawled site, so a caller that may follow it knows where it leads.
export class ForeignRedirect extends Error {
  constructor(readonly target: URL) {
    super(outOfScope);
  }
}
export function checkScope(url: URL, domain: string) {
  httpUrl(url.href);
  if (url.href.length > 2048) throw new Error('The URL exceeds the 2048-character collection limit.');
  if (!matchesHost(url.hostname, domain) || (url.port && !['80', '443'].includes(url.port)))
    throw new Error(outOfScope);
}
type RequestOptions = {
  accept?: string;
  byteLimit?: number;
  signal?: AbortSignal;
  onBytes?: (bytes: number) => void;
  // A link check needs the status only, so the body is discarded unread.
  statusOnly?: boolean;
  lookup?: (host: string) => Promise<LookupAddress[]>;
};
// What the crawler needs from a page read, so a test stand-in with standard headers can take the place of fetchPublic.
export interface FetchedPage { status: number; body: string; headers: { get(name: string): string | null } }
export type PageFetch = (url: URL, domain: string, options?: RequestOptions) => Promise<FetchedPage>;
export async function fetchPublic(url: URL, domain: string, options: RequestOptions = {}) {
  checkScope(url, domain);
  const dispatcher = await pinnedAgent(url, { lookup: options.lookup });
  try {
    options.signal?.throwIfAborted();
    const res = await fetch(url, {
      dispatcher,
      redirect: 'manual',
      headers: { 'user-agent': crawlerUserAgent, accept: options.accept ?? 'text/html,text/plain;q=0.8' },
      signal: options.signal ? AbortSignal.any([options.signal, AbortSignal.timeout(12000)]) : AbortSignal.timeout(12000),
    });
    if (options.statusOnly) {
      await res.body?.cancel();
      return { status: res.status, body: '', headers: res.headers };
    }
    const chunks: Buffer[] = [];
    let bytes = 0;
    for await (const chunk of res.body ?? []) {
      options.onBytes?.(chunk.length);
      bytes += chunk.length;
      if (bytes > (options.byteLimit ?? maxBytes))
        throw new Error(
          options.byteLimit
            ? 'Sitemap exceeds the XML byte limit.'
            : 'Page exceeds the 2 MB collection limit.',
        );
      chunks.push(Buffer.from(chunk));
    }
    return { status: res.status, body: Buffer.concat(chunks).toString('utf8'), headers: res.headers };
  } finally {
    await dispatcher.close();
  }
}

export function crawler(domain: string, fetchResource: PageFetch = fetchPublic, signal?: AbortSignal) {
  const rules = new Map<string, ReturnType<typeof robotsParser>>();
  const visitedAt = new Map<string, number>();
  async function policy(origin: string) {
    const cached = rules.get(origin);
    if (cached) return cached;
    let url = new URL('/robots.txt', origin);
    let res = await fetchResource(url, domain);
    for (let redirects = 0; res.status >= 300 && res.status < 400 && redirects < 4; redirects++) {
      const location = res.headers.get('location');
      if (!location) break;
      url = httpUrl(new URL(location, url).href);
      checkScope(url, domain);
      res = await fetchResource(url, domain);
    }
    if (![404, 410].includes(res.status) && (res.status < 200 || res.status >= 300))
      throw new Error('Unable to establish crawl permissions from robots.txt.');
    const p = robotsParser(new URL('/robots.txt', origin).href, res.status === 200 ? res.body : '');
    rules.set(origin, p);
    return p;
  }
  async function get(initial: URL, options?: RequestOptions) {
    let url = initial;
    for (let r = 0; r <= 4; r++) {
      checkScope(url, domain);
      const p = await policy(url.origin);
      if (p.isAllowed(url.href, crawlerToken) === false)
        throw new Error('Crawl disallowed by robots.txt.');
      const delay = (p.getCrawlDelay(crawlerToken) ?? 0) * 1000;
      if (delay > 5000)
        throw new Error('This site requests a crawl delay beyond the interactive scan budget.');
      const pause = (visitedAt.get(url.origin) ?? 0) + delay - Date.now();
      if (pause > 0) await wait(pause, undefined, { signal });
      visitedAt.set(url.origin, Date.now());
      const res = await fetchResource(url, domain, options);
      if ([301, 302, 303, 307, 308].includes(res.status)) {
        const target = res.headers.get('location');
        if (!target) throw new Error('Redirect is missing its destination.');
        url = httpUrl(new URL(target, url).href);
        if (!matchesHost(url.hostname, domain)) throw new ForeignRedirect(url);
        continue;
      }
      return { ...res, url };
    }
    throw new Error('Page exceeds redirect limit.');
  }
  return {
    get,
    async declaredSitemaps(origin: string) {
      return (await policy(origin)).getSitemaps();
    },
  };
}
