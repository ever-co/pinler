import { load, type CheerioAPI } from 'cheerio';
import { auditBudget, AuditLimit, auditLimits } from './audit-budget.js';
import { crawler, crawlerToken, fetchPublic, ForeignRedirect, type FetchedPage } from './crawler.js';
import { discoverSitemaps } from './sitemaps.js';
import { httpUrl, matchesHost } from './contracts.js';
import { LookupGate } from './lookup-gate.js';

export const publicCheckLimits = {
  page: { ...auditLimits, durationMs: 40_000, requests: 320, transferBytes: 12_000_000 },
  site: { ...auditLimits, durationMs: 75_000, requests: 420, transferBytes: 30_000_000 },
  sitemap: { ...auditLimits, durationMs: 40_000, requests: 30, transferBytes: 40_000_000 },
  headings: 500,
  linksPerPage: 150,
  linksPerSite: 200,
  sitePages: 10,
  sitemapUrls: 5_000,
  sitemapDocuments: 25,
  sitemapBytes: 10_000_000,
  canonicalHops: 5,
  linkRedirects: 5,
  linkConcurrency: 8,
  requestsPerOtherHost: 50,
};

// Anyone can name the hosts these checks look up, including hosts whose name servers never answer. Their lookups
// use at most two of libuv's threads and give up after 10 seconds, so file, zlib and crypto work keeps running.
const publicLookups = new LookupGate(2, 10_000);
const publicFetch: typeof fetchPublic = (url, domain, options = {}) => fetchPublic(url, domain, { ...options, lookup: publicLookups.lookup });

// A failure the person can act on. Its message is safe to show as is.
export class PublicCheckError extends Error {}

type Budget = ReturnType<typeof auditBudget>;
type Page = {
  requestedUrl: string;
  finalUrl: string;
  status: number;
  headers: FetchedPage['headers'];
  body: string;
  siteRedirects: string[];
};
type Severity = 'error' | 'warning' | 'info' | 'ok';
type Finding = { severity: Severity; code: string; message: string };

const ownMessages = new Map([
  ['Crawl disallowed by robots.txt.', "This site's robots.txt does not allow Pinler's crawler (" + crawlerToken + ') to read this page.'],
  ['The crawl is limited to public pages on the project domain.', 'Only public web pages on ports 80 and 443 can be checked.'],
]);
const networkMessages: Record<string, string> = {
  ENOTFOUND: 'The host name does not resolve. Check the address.',
  EAI_AGAIN: 'The host name could not be resolved right now. Try again in a minute.',
  ECONNREFUSED: 'The site refused the connection.',
  ECONNRESET: 'The site closed the connection.',
  UND_ERR_CONNECT_TIMEOUT: 'The site did not answer in time.',
  UND_ERR_HEADERS_TIMEOUT: 'The site did not answer in time.',
  CERT_HAS_EXPIRED: "The site's TLS certificate has expired.",
  ERR_TLS_CERT_ALTNAME_INVALID: "The site's TLS certificate does not cover this host name.",
  UNABLE_TO_VERIFY_LEAF_SIGNATURE: "The site's TLS certificate could not be verified.",
  DEPTH_ZERO_SELF_SIGNED_CERT: 'The site uses a self-signed TLS certificate.',
  SELF_SIGNED_CERT_IN_CHAIN: 'The site uses a self-signed TLS certificate.',
};

function errorCode(error: unknown): string {
  const direct = (error as { code?: unknown })?.code;
  if (typeof direct === 'string') return direct;
  const cause = (error as { cause?: { code?: unknown } })?.cause?.code;
  if (typeof cause === 'string') return cause;
  return '';
}

export function describeFailure(error: unknown): string {
  if (error instanceof PublicCheckError || error instanceof AuditLimit) return error.message;
  const name = (error as { name?: unknown })?.name;
  if (name === 'TimeoutError' || name === 'AbortError') return 'The site did not answer in time.';
  const known = networkMessages[errorCode(error)];
  if (known) return known;
  if (!(error instanceof Error) || error.constructor !== Error) return 'The address could not be fetched.';
  return ownMessages.get(error.message) ?? error.message;
}

// Accepts what a person types: a full URL or a bare host name.
export function publicTarget(raw: string): URL {
  let withScheme = raw.trim();
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(withScheme)) withScheme = 'https://' + withScheme;
  let url: URL;
  try {
    url = httpUrl(withScheme);
  } catch {
    throw new PublicCheckError('Enter a public web address that starts with http:// or https://.');
  }
  if (url.href.length > 2048) throw new PublicCheckError('The address is longer than 2048 characters.');
  if (!url.hostname.includes('.') && !url.hostname.includes(':'))
    throw new PublicCheckError('Enter a public web address with a full host name.');
  url.hash = '';
  return url;
}

export function siteDomain(url: URL): string {
  return url.hostname.toLowerCase().replace(/^www\./, '');
}

function sameSite(url: URL, domain: string): boolean {
  return matchesHost(url.hostname.toLowerCase(), domain);
}

async function openPage(start: URL, budget: Budget, client?: ReturnType<typeof crawler>): Promise<Page> {
  const siteRedirects: string[] = [];
  let url = start;
  let reader = client ?? crawler(siteDomain(url), budget.fetch, budget.signal);
  for (let site = 0; site < 4; site++) {
    try {
      const res = await reader.get(url);
      res.url.hash = '';
      return { requestedUrl: start.href, finalUrl: res.url.href, status: res.status, headers: res.headers, body: res.body, siteRedirects };
    } catch (error) {
      // A page reached by a site crawl is read on that site only. Its link check still says where it leads.
      const staysOnSite = client !== undefined;
      if (!(error instanceof ForeignRedirect) || staysOnSite) throw error;
      siteRedirects.push(error.target.href);
      url = error.target;
      reader = crawler(siteDomain(url), budget.fetch, budget.signal);
    }
  }
  throw new PublicCheckError('The address redirects across too many sites.');
}

function succeeded(status: number): boolean {
  return status >= 200 && status < 300;
}

// Bot protection in front of a site often answers 401 or 403 to crawlers, which reads like a broken page.
function statusFailure(status: number): string {
  const refused = status === 401 || status === 403;
  if (refused) {
    return 'The site answered HTTP ' + status + ' and did not let Pinler read the page. If a firewall or bot protection is in front of it, allow the ' + crawlerToken + ' user agent.';
  }
  return 'The page returned HTTP ' + status + '.';
}

function redirected(status: number): boolean {
  return status >= 300 && status < 400;
}

function isHtml(page: Page): boolean {
  return /text\/html|application\/xhtml\+xml/i.test(page.headers.get('content-type') ?? '');
}

function requireHtml(page: Page) {
  if (!succeeded(page.status)) throw new PublicCheckError(statusFailure(page.status));
  if (!isHtml(page)) throw new PublicCheckError('The address did not return an HTML page.');
}

async function guarded<T>(work: () => Promise<T>): Promise<T> {
  try {
    return await work();
  } catch (error) {
    if (error instanceof PublicCheckError) throw error;
    throw new PublicCheckError(describeFailure(error));
  }
}

function cleanText(value: string): string {
  return value.replace(/\s+/g, ' ').trim();
}

function escapeHtml(value: string): string {
  return value.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function escapeMarkdown(value: string): string {
  return value.replace(/([\\[\]*_`])/g, '\\$1');
}

type Heading = { level: number; text: string; id: string | null };

function outlineHtml(headings: Heading[]): string {
  const lines: string[] = [];
  const open: number[] = [];
  for (const heading of headings) {
    while (open.length && open[open.length - 1]! > heading.level) {
      lines.push('</li></ul>');
      open.pop();
    }
    const sibling = open.length > 0 && open[open.length - 1] === heading.level;
    if (sibling) lines.push('</li>');
    else {
      lines.push('<ul>');
      open.push(heading.level);
    }
    let item = escapeHtml(heading.text);
    if (heading.id) item = '<a href="#' + escapeHtml(heading.id) + '">' + item + '</a>';
    lines.push('<li>' + item);
  }
  while (open.pop() !== undefined) lines.push('</li></ul>');
  return lines.join('\n');
}

function outlineFindings(headings: Heading[]): Finding[] {
  const findings: Finding[] = [];
  const primary = headings.filter((heading) => heading.level === 1).length;
  if (primary === 0) findings.push({ severity: 'error', code: 'no-h1', message: 'The page has no H1. Give it one heading that names its topic.' });
  if (primary > 1)
    findings.push({ severity: 'warning', code: 'several-h1', message: 'The page has ' + primary + ' H1 headings. Most pages need one.' });
  const empty = headings.filter((heading) => !heading.text).length;
  if (empty) findings.push({ severity: 'warning', code: 'empty-heading', message: empty + ' headings have no text.' });
  let previous = 0;
  let skips = 0;
  for (const heading of headings) {
    const skipped = previous > 0 && heading.level > previous + 1;
    if (skipped && skips < 10)
      findings.push({
        severity: 'warning', code: 'skipped-level',
        message: 'H' + previous + ' is followed by H' + heading.level + ' "' + heading.text.slice(0, 80) + '", which skips a level.',
      });
    if (skipped) skips++;
    previous = heading.level;
  }
  if (!findings.length) findings.push({ severity: 'ok', code: 'outline-ok', message: 'One H1 and no skipped heading levels.' });
  return findings;
}

function readHeadings($: CheerioAPI): { headings: Heading[]; limited: boolean } {
  const elements = $('h1,h2,h3,h4,h5,h6').toArray();
  const headings = elements.slice(0, publicCheckLimits.headings).map((element) => ({
    level: Number(element.tagName.slice(1)),
    text: cleanText($(element).text()),
    id: $(element).attr('id')?.trim() || null,
  }));
  return { headings, limited: elements.length > publicCheckLimits.headings };
}

export async function pageOutline(target: URL, fetchResource = publicFetch) {
  return guarded(async () => {
    const budget = auditBudget(fetchResource, publicCheckLimits.page);
    const page = await openPage(target, budget);
    requireHtml(page);
    const $ = load(page.body);
    const { headings, limited } = readHeadings($);
    const text = headings.map((heading) => '  '.repeat(heading.level - 1) + heading.text).join('\n');
    const markdown = headings.map((heading) => '  '.repeat(heading.level - 1) + '- ' + escapeMarkdown(heading.text)).join('\n');
    return {
      url: page.requestedUrl,
      finalUrl: page.finalUrl,
      status: page.status,
      title: cleanText($('title').first().text()) || null,
      headings,
      limited,
      outline: { text, markdown, html: outlineHtml(headings) },
      findings: outlineFindings(headings),
    };
  });
}

function looksLikeSitemap(url: URL): boolean {
  return /\.xml$/i.test(url.pathname) || /sitemap/i.test(url.pathname);
}

export async function sitemapUrls(target: URL, fetchResource = publicFetch) {
  return guarded(async () => {
    const budget = auditBudget(fetchResource, publicCheckLimits.sitemap);
    const domain = siteDomain(target);
    const client = crawler(domain, budget.fetch, budget.signal);
    let configured: URL | undefined;
    if (looksLikeSitemap(target)) configured = target;
    const start = new URL('/', target);
    const found = await discoverSitemaps(start, configured, domain, client, 50, {
      documents: publicCheckLimits.sitemapDocuments,
      entries: publicCheckLimits.sitemapUrls,
      responseBytes: publicCheckLimits.sitemapBytes,
    });
    const sitemaps = found.documents.map((document) => ({
      url: document.url ?? '',
      result: document.value,
      entries: (document.details?.entriesFound as number | undefined) ?? null,
      reason: (document.details?.reason as string | undefined) ?? null,
    }));
    if (!found.read) {
      const reason = sitemaps.find((sitemap) => sitemap.reason)?.reason;
      if (reason) throw new PublicCheckError('No sitemap could be read: ' + reason);
      throw new PublicCheckError('No sitemap could be read. Enter the sitemap address directly.');
    }
    const urls = [...found.pages.keys()];
    return {
      url: target.href,
      source: found.source,
      sitemaps,
      urls,
      total: urls.length,
      limited: found.reasons.has('Sitemap entry limit reached.') || found.reasons.has('Sitemap document limit reached.'),
      skippedLocations: found.skippedLocations,
      notes: [...found.reasons],
    };
  });
}

type Declaration = { source: 'html' | 'header'; href: string; resolved: string | null; inHead: boolean };

function headerCanonicals(page: Page): string[] {
  const header = page.headers.get('link') ?? '';
  const values: string[] = [];
  for (const match of header.matchAll(/<([^>]*)>\s*;([^,]*)/g)) {
    if (/\brel\s*=\s*"?[^"]*\bcanonical\b/i.test(match[2]!)) values.push(match[1]!.trim());
  }
  return values;
}

function resolveAgainst(href: string, base: string): string | null {
  try {
    const url = httpUrl(new URL(href, base).href);
    url.hash = '';
    return url.href;
  } catch {
    return null;
  }
}

function documentBase($: CheerioAPI, pageUrl: string): string {
  const declared = $('base[href]').first().attr('href');
  if (!declared) return pageUrl;
  return resolveAgainst(declared, pageUrl) ?? pageUrl;
}

function readDeclarations(page: Page, $: CheerioAPI): Declaration[] {
  const base = documentBase($, page.finalUrl);
  const html = $('link[rel]')
    .toArray()
    .filter((element) => /(^|\s)canonical(\s|$)/i.test($(element).attr('rel') ?? ''))
    .map((element) => {
      const href = ($(element).attr('href') ?? '').trim();
      return { source: 'html' as const, href, resolved: resolveAgainst(href, base), inHead: $(element).closest('head').length > 0 };
    });
  const header = headerCanonicals(page).map((href) => ({
    source: 'header' as const, href, resolved: resolveAgainst(href, page.finalUrl), inHead: true,
  }));
  return [...html, ...header];
}

function robotsDirectives(page: Page, $: CheerioAPI): string {
  const meta = $('meta[name="robots" i],meta[name="googlebot" i]').map((_index, element) => $(element).attr('content') ?? '').get();
  return [page.headers.get('x-robots-tag') ?? '', ...meta].filter(Boolean).join(', ');
}

function isNoindex(directives: string): boolean {
  return /\bnoindex\b|\bnone\b/i.test(directives);
}

function declarationFindings(page: Page, declarations: Declaration[]): Finding[] {
  const findings: Finding[] = [];
  if (!declarations.length) {
    findings.push({ severity: 'warning', code: 'missing', message: 'No canonical is declared. Search engines will choose one themselves.' });
    return findings;
  }
  const distinct = new Set(declarations.map((declaration) => declaration.resolved ?? declaration.href));
  if (distinct.size > 1)
    findings.push({ severity: 'error', code: 'conflicting', message: 'The page declares ' + distinct.size + ' different canonicals. Search engines may ignore all of them. Keep one.' });
  else if (declarations.length > 1)
    findings.push({ severity: 'warning', code: 'repeated', message: 'The same canonical is declared ' + declarations.length + ' times. Keep one.' });
  for (const declaration of declarations) {
    if (!declaration.resolved) {
      findings.push({ severity: 'error', code: 'invalid', message: 'The canonical "' + declaration.href.slice(0, 200) + '" is not a valid web address.' });
      continue;
    }
    if (!declaration.inHead)
      findings.push({ severity: 'error', code: 'in-body', message: 'A canonical inside <body> is ignored. Move it into <head>.' });
    if (!/^https?:\/\//i.test(declaration.href))
      findings.push({ severity: 'warning', code: 'relative', message: 'The canonical "' + declaration.href.slice(0, 200) + '" is relative. Use an absolute address.' });
    const canonical = new URL(declaration.resolved);
    const current = new URL(page.finalUrl);
    if (!sameSite(canonical, siteDomain(current)) && !sameSite(current, siteDomain(canonical)))
      findings.push({ severity: 'warning', code: 'cross-domain', message: 'The canonical points to another site (' + canonical.hostname + '). Search engines are asked to index that site instead of this page.' });
    if (current.protocol === 'https:' && canonical.protocol === 'http:')
      findings.push({ severity: 'warning', code: 'insecure', message: 'This HTTPS page names an HTTP canonical. Use the HTTPS address.' });
  }
  return findings;
}

type Hop = { url: string; finalUrl: string | null; status: number | null; canonical: string | null; noindex: boolean; reason: string | null };

async function readHop(url: string, budget: Budget): Promise<Hop> {
  try {
    const page = await openPage(new URL(url), budget);
    let markup = '';
    if (isHtml(page) && succeeded(page.status)) markup = page.body;
    const $ = load(markup);
    const declarations = readDeclarations(page, $);
    const canonical = declarations.find((declaration) => declaration.resolved)?.resolved ?? null;
    return { url, finalUrl: page.finalUrl, status: page.status, canonical, noindex: isNoindex(robotsDirectives(page, $)), reason: null };
  } catch (error) {
    if (error instanceof AuditLimit) throw error;
    return { url, finalUrl: null, status: null, canonical: null, noindex: false, reason: describeFailure(error) };
  }
}

function onwardCanonical(hop: Hop): string | null {
  if (!hop.canonical) return null;
  const pointsAtItself = hop.canonical === hop.url || hop.canonical === hop.finalUrl;
  if (pointsAtItself) return null;
  return hop.canonical;
}

function chainFindings(start: string, chain: Hop[], looped: string | null): Finding[] {
  const findings: Finding[] = [];
  const target = chain[0];
  if (!target) {
    findings.push({ severity: 'ok', code: 'self', message: 'The canonical points to this page.' });
    return findings;
  }
  if (target.reason) findings.push({ severity: 'error', code: 'target-unreachable', message: 'The canonical target could not be read: ' + target.reason });
  const failed = target.status !== null && !succeeded(target.status);
  if (failed) findings.push({ severity: 'error', code: 'target-status', message: 'The canonical target returns HTTP ' + target.status + '. Point the canonical at a live page.' });
  const moved = target.finalUrl !== null && target.finalUrl !== target.url;
  if (moved) findings.push({ severity: 'warning', code: 'target-redirects', message: 'The canonical target redirects to ' + target.finalUrl + '. Point the canonical at the final address.' });
  if (target.noindex) findings.push({ severity: 'error', code: 'target-noindex', message: 'The canonical target is marked noindex, so neither page may be indexed.' });
  if (looped) findings.push({ severity: 'error', code: 'loop', message: 'The canonicals form a loop: ' + [start, ...chain.map((hop) => hop.url), looped].join(' > ') + '.' });
  else if (chain.length > 1) findings.push({ severity: 'warning', code: 'chain', message: 'The canonical leads through ' + chain.length + ' pages. Point it directly at the final page.' });
  return findings;
}

export async function canonicalCheck(target: URL, fetchResource = publicFetch) {
  return guarded(async () => {
    const budget = auditBudget(fetchResource, publicCheckLimits.page);
    const page = await openPage(target, budget);
    requireHtml(page);
    const $ = load(page.body);
    const declarations = readDeclarations(page, $);
    const directives = robotsDirectives(page, $);
    const findings = declarationFindings(page, declarations);
    const resolved = [...new Set(declarations.map((declaration) => declaration.resolved).filter((value): value is string => Boolean(value)))];
    const chain: Hop[] = [];
    let looped: string | null = null;
    const visited = new Set([page.requestedUrl, page.finalUrl]);
    let next: string | null = null;
    if (resolved.length === 1) next = resolved[0]!;
    const unvisited = (url: string | null): url is string => url !== null && !visited.has(url);
    while (unvisited(next) && chain.length < publicCheckLimits.canonicalHops) {
      const hop = await readHop(next, budget);
      chain.push(hop);
      visited.add(next);
      if (hop.finalUrl) visited.add(hop.finalUrl);
      const onward = onwardCanonical(hop);
      if (onward && visited.has(onward)) looped = onward;
      next = onward;
    }
    const pointsHere = resolved.length === 1 && chain.length === 0;
    if (resolved.length === 1) findings.push(...chainFindings(page.finalUrl, chain, looped));
    const namesAnotherPage = !pointsHere && resolved.length > 0;
    if (isNoindex(directives) && namesAnotherPage)
      findings.push({ severity: 'warning', code: 'noindex-conflict', message: 'The page is noindex and also names a canonical. Use one signal.' });
    return {
      url: page.requestedUrl,
      finalUrl: page.finalUrl,
      status: page.status,
      siteRedirects: page.siteRedirects,
      robots: directives || null,
      declarations,
      chain,
      findings,
    };
  });
}

export async function readRobotsTxt(target: URL, fetchResource = publicFetch) {
  return guarded(async () => {
    const budget = auditBudget(fetchResource, publicCheckLimits.page);
    let url = new URL('/robots.txt', target);
    for (let hops = 0; hops <= publicCheckLimits.linkRedirects; hops++) {
      const res = await budget.fetch(url, siteDomain(url), { accept: 'text/plain,*/*;q=0.5' });
      const location = res.headers.get('location');
      if (redirected(res.status) && location) {
        url = httpUrl(new URL(location, url).href);
        continue;
      }
      const missing = res.status === 404 || res.status === 410;
      if (missing) return { source: url.href, status: res.status, text: '' };
      if (!succeeded(res.status)) throw new PublicCheckError('robots.txt returned HTTP ' + res.status + '. Crawlers treat a server error as a full block.');
      return { source: url.href, status: res.status, text: res.body };
    }
    throw new PublicCheckError('robots.txt redirects more than ' + publicCheckLimits.linkRedirects + ' times.');
  });
}

type Outcome = 'ok' | 'redirected' | 'broken' | 'blocked' | 'error' | 'not checked';
type LinkCheck = { url: string; status: number | null; finalUrl: string | null; redirects: number; outcome: Outcome; reason: string | null };
type LinkFound = { url: URL; text: string; foundOn: Set<string> };

function outcomeOf(status: number, redirects: number): { outcome: Outcome; reason: string | null } {
  if (succeeded(status) && redirects > 0) return { outcome: 'redirected', reason: null };
  if (succeeded(status)) return { outcome: 'ok', reason: null };
  if ([401, 403, 429, 999].includes(status))
    return { outcome: 'blocked', reason: 'The site refused an automated check (HTTP ' + status + '). Open the link in a browser to confirm.' };
  if (redirected(status)) return { outcome: 'error', reason: 'The redirect has no destination.' };
  return { outcome: 'broken', reason: 'HTTP ' + status };
}

const otherHostReason = 'This check already sent ' + publicCheckLimits.requestsPerOtherHost + ' requests to that site, the most it sends to one other site.';
const otherHostNote = 'One check sends at most ' + publicCheckLimits.requestsPerOtherHost + ' requests to the same other site, so some links to it were not checked.';

// A page lists whatever links its author wants, so one check never sends more than a few dozen requests to a site it does not check.
function otherHostAllowance(domain: string) {
  const used = new Map<string, number>();
  return (url: URL): boolean => {
    if (sameSite(url, domain)) return true;
    const host = url.hostname.toLowerCase();
    const count = used.get(host) ?? 0;
    if (count >= publicCheckLimits.requestsPerOtherHost) return false;
    used.set(host, count + 1);
    return true;
  };
}

async function checkLink(link: URL, budget: Budget, allowed: (url: URL) => boolean): Promise<LinkCheck> {
  let current = link;
  let redirects = 0;
  try {
    while (redirects <= publicCheckLimits.linkRedirects) {
      if (!allowed(current)) return { url: link.href, status: null, finalUrl: null, redirects, outcome: 'not checked', reason: otherHostReason };
      const res = await budget.fetch(current, siteDomain(current), { statusOnly: true, accept: '*/*' });
      const location = res.headers.get('location');
      if (!redirected(res.status) || !location) return { url: link.href, status: res.status, finalUrl: current.href, redirects, ...outcomeOf(res.status, redirects) };
      current = httpUrl(new URL(location, current).href);
      redirects++;
    }
    return { url: link.href, status: null, finalUrl: current.href, redirects, outcome: 'error', reason: 'The link redirects more than ' + publicCheckLimits.linkRedirects + ' times.' };
  } catch (error) {
    let outcome: Outcome = 'error';
    if (error instanceof AuditLimit) outcome = 'not checked';
    return { url: link.href, status: null, finalUrl: null, redirects, outcome, reason: describeFailure(error) };
  }
}

const skippedSchemes = /^(mailto|tel|sms|javascript|data|ftp|file|blob):/i;

function collectLinks($: CheerioAPI, pageUrl: string, into: Map<string, LinkFound>, cap: number): { limited: boolean; skipped: number } {
  const base = documentBase($, pageUrl);
  let limited = false;
  let skipped = 0;
  for (const element of $('a[href],area[href]').toArray()) {
    const href = ($(element).attr('href') ?? '').trim();
    const samePageAnchor = href.startsWith('#');
    const notWeb = skippedSchemes.test(href);
    if (!href || samePageAnchor || notWeb) {
      skipped++;
      continue;
    }
    const resolved = resolveAgainst(href, base);
    if (!resolved) {
      skipped++;
      continue;
    }
    const known = into.get(resolved);
    if (known) {
      known.foundOn.add(pageUrl);
      continue;
    }
    if (into.size >= cap) {
      limited = true;
      continue;
    }
    into.set(resolved, { url: new URL(resolved), text: cleanText($(element).text()).slice(0, 120), foundOn: new Set([pageUrl]) });
  }
  return { limited, skipped };
}

async function inBatches<T, R>(items: T[], size: number, work: (item: T) => Promise<R>): Promise<R[]> {
  const results: R[] = new Array(items.length);
  let next = 0;
  async function worker() {
    while (next < items.length) {
      const index = next++;
      results[index] = await work(items[index]!);
    }
  }
  await Promise.all(Array.from({ length: Math.min(size, items.length) }, worker));
  return results;
}

const fileExtension = /\.(pdf|jpe?g|png|gif|webp|svg|zip|gz|mp4|mp3|webm|docx?|xlsx?|pptx?|csv|json|xml|txt)$/i;

function pageCount(value: number | undefined): number {
  if (value === undefined) return publicCheckLimits.sitePages;
  if (!Number.isInteger(value) || value < 1 || value > publicCheckLimits.sitePages)
    throw new PublicCheckError('Choose from 1 to ' + publicCheckLimits.sitePages + ' pages.');
  return value;
}

export async function brokenLinks(target: URL, options: { scope: 'page' | 'site'; maxPages?: number }, fetchResource = publicFetch) {
  return guarded(async () => {
    const site = options.scope === 'site';
    let maxPages = 1;
    let linkCap = publicCheckLimits.linksPerPage;
    let limits = publicCheckLimits.page;
    if (site) {
      maxPages = pageCount(options.maxPages);
      linkCap = publicCheckLimits.linksPerSite;
      limits = publicCheckLimits.site;
    }
    const budget = auditBudget(fetchResource, limits);
    const first = await openPage(target, budget);
    requireHtml(first);
    const domain = siteDomain(new URL(first.finalUrl));
    const client = crawler(domain, budget.fetch, budget.signal);
    const links = new Map<string, LinkFound>();
    const known = new Map<string, LinkCheck>();
    const pages: { url: string; status: number | null; links: number; reason: string | null }[] = [];
    const notes = new Set<string>();
    let skipped = 0;
    const queue = [first.finalUrl];
    const queued = new Set(queue);
    while (queue.length && pages.length < maxPages) {
      const url = queue.shift()!;
      let page = first;
      try {
        if (url !== first.finalUrl) page = await openPage(new URL(url), budget, client);
      } catch (error) {
        if (error instanceof AuditLimit) {
          notes.add(error.message);
          break;
        }
        if (error instanceof ForeignRedirect) {
          pages.push({ url, status: null, links: 0, reason: 'It redirects to another site, ' + error.target.host + ', so its links were not read.' });
          continue;
        }
        pages.push({ url, status: null, links: 0, reason: describeFailure(error) });
        continue;
      }
      const hops = Number(page.finalUrl !== url);
      known.set(url, { url, status: page.status, finalUrl: page.finalUrl, redirects: hops, ...outcomeOf(page.status, hops) });
      if (!isHtml(page) || !succeeded(page.status)) {
        pages.push({ url, status: page.status, links: 0, reason: null });
        continue;
      }
      const before = links.size;
      const collected = collectLinks(load(page.body), page.finalUrl, links, linkCap);
      skipped += collected.skipped;
      if (collected.limited) notes.add('Only the first ' + linkCap + ' distinct links were checked.');
      pages.push({ url: page.finalUrl, status: page.status, links: links.size - before, reason: null });
      if (!site) break;
      for (const found of links.values()) {
        const candidate = found.url.href;
        const internal = sameSite(found.url, domain) && !fileExtension.test(found.url.pathname);
        if (!internal || queued.has(candidate)) continue;
        queued.add(candidate);
        queue.push(candidate);
      }
    }
    const unread = queue.length > 0 && pages.length >= maxPages;
    const pagesLimited = site && unread;
    const pending = [...links.values()].filter((found) => !known.has(found.url.href));
    const allowed = otherHostAllowance(domain);
    const checked = await inBatches(pending, publicCheckLimits.linkConcurrency, (found) => checkLink(found.url, budget, allowed));
    for (const check of checked) known.set(check.url, check);
    const results = [...links.values()].map((found) => ({
      ...known.get(found.url.href)!,
      text: found.text,
      internal: sameSite(found.url, domain),
      foundOn: [...found.foundOn].slice(0, 5),
    }));
    const count = (outcome: Outcome) => results.filter((link) => link.outcome === outcome).length;
    const stoppedByBudget = (link: LinkCheck) => link.outcome === 'not checked' && link.reason !== otherHostReason;
    if (results.some(stoppedByBudget)) notes.add('The time or request limit stopped the check before every link was tested.');
    if (results.some((link) => link.reason === otherHostReason)) notes.add(otherHostNote);
    return {
      url: first.requestedUrl,
      finalUrl: first.finalUrl,
      scope: options.scope,
      pages,
      links: results,
      summary: {
        total: results.length, ok: count('ok'), redirected: count('redirected'), broken: count('broken'),
        blocked: count('blocked'), errors: count('error'), notChecked: count('not checked'), skipped,
      },
      limits: { links: linkCap, pages: maxPages, pagesLimited },
      notes: [...notes],
    };
  });
}
