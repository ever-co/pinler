import { maxAuditPages } from '@ever-pinler/plugin-sdk';
import { auditBudget, AuditLimit, auditLimits } from './audit-budget.js';
import { inspectPage, optionalPageRuleIds } from './rules.js';
import { load } from 'cheerio';
import { z } from 'zod';
import { checkScope, crawler, fetchPublic } from './crawler.js';
import { discoverSitemaps } from './sitemaps.js';
import {
  httpUrl,
  matchesHost,
  projectHost,
  textField,
  type Context,
  type Input,
  type ResearchPlugin,
  type Result,
} from './contracts.js';

function pageCount(value: unknown) {
  if (value === undefined) return 1;
  const count = typeof value === 'number' || (typeof value === 'string' && /^\d+$/.test(value.trim())) ? Number(value) : NaN;
  if (!Number.isInteger(count) || count < 1 || count > maxAuditPages)
    throw new Error('Maximum pages must be an integer from 1 to ' + maxAuditPages + '.');
  return count;
}

export const pageAudit = {
  id: 'page-audit',
  name: 'Site audit',
  version: 1,
  configured: () => true,
  validateInput(_cap: string, input: Input) { pageCount(input.maxPages); },
  operations: {
    audit: {
      sampleFields: ['html'],
      description:
        'Inspect public pages, optionally using XML sitemaps for discovery, or analyze a saved HTML snapshot.',
      fields: [
        textField('url', 'Starting URL'),
        { name: 'html', label: 'HTML snapshot (optional)', type: 'textarea' },
        { name: 'maxPages', label: `Maximum pages (1–${maxAuditPages})`, type: 'number', min: 1, max: maxAuditPages },
        { name: 'discovery', label: 'Page discovery', type: 'select', options: ['links', 'sitemaps'] },
        textField('sitemapUrl', 'Sitemap URL (optional)'),
        {
          name: 'pageRule', label: 'Optional page rule', type: 'select',
          get options() { return optionalPageRuleIds(); },
        },
      ],
    },
  },
  async run(_cap: string, input: Input, ctx: Context, fetchResource = fetchPublic, limits = auditLimits) {
    const args = z
      .object({
        url: z.string().max(2048).optional(),
        html: z.string().min(1).max(2_000_000).optional(),
        maxPages: z.unknown().transform(pageCount).default(1),
        discovery: z.enum(['links', 'sitemaps']).optional(),
        sitemapUrl: z.string().min(1).max(2048).optional(),
        pageRule: z.string().refine((id) => optionalPageRuleIds().includes(id), 'Unknown optional page rule.').optional(),
      })
      .parse(input);
    const domain = projectHost(ctx),
      start = httpUrl(args.url || 'https://' + domain);
    if (!matchesHost(start.hostname, domain))
      throw new Error('The starting URL must belong to the project domain.');
    const withSitemaps = args.discovery === 'sitemaps' || args.sitemapUrl !== undefined;
    if (args.discovery === 'links' && args.sitemapUrl)
      throw new Error('Select sitemap discovery to use a sitemap URL.');
    if (withSitemaps && args.html)
      throw new Error(
        'Sitemap discovery requires a live URL audit. Remove the HTML snapshot to continue.',
      );
    const configured = args.sitemapUrl ? httpUrl(args.sitemapUrl) : undefined;
    if (configured) {
      checkScope(configured, domain);
      configured.hash = '';
    }
    if (!args.html) start.hash = '';
    const budget = auditBudget(fetchResource, limits);
    const client = crawler(domain, budget.fetch, budget.signal);
    const sitemap = withSitemaps ? await discoverSitemaps(start, configured, domain, client, args.maxPages) : undefined;
    const queue = [{ url: start, source: 'start', from: start.href }];
    const seen = new Set([start.href]);
    for (const [href, from] of sitemap?.pages ?? []) {
      if (!seen.has(href)) {
        queue.push({ url: new URL(href), source: 'sitemap', from });
        seen.add(href);
      }
    }
    const inspected = new Set<string>();
    const attempts: {
      requestedUrl: string;
      source: string;
      from: string;
      finalUrl?: string;
      outcome: string;
    }[] = [];
    const collected: Result = { observations: [], recommendations: [] };
    const pageReasons = new Set<string>();
    let attempted = 0;
    let linkCandidatesLimited = false;
    while (queue.length && attempted < args.maxPages) {
      try { budget.checkTime(); } catch (error) {
        if (!(error instanceof AuditLimit)) throw error;
        pageReasons.add(error.message);
        break;
      }
      const candidate = queue.shift()!;
      let url = candidate.url;
      if (inspected.has(url.href)) continue;
      attempted++;
      const attempt = {
        requestedUrl: url.href,
        source: candidate.source,
        from: candidate.from,
        outcome: 'unavailable',
        finalUrl: undefined as string | undefined,
      };
      attempts.push(attempt);
      const result: Result = { observations: [], recommendations: [] };
      const inspect = async () => {
        let html = args.html,
          headerRobots = '';
        const observe = (label: string, value: string | number | null, kind = 'audit') =>
          result.observations.push({
            kind,
            label,
            value,
            url: url.href,
            details: { method: args.html ? 'snapshot' : 'http' },
          }) - 1;
        const recommend = (
          title: string,
          reason: string,
          id: number,
          priority: 'high' | 'medium' | 'low' = 'medium',
        ) => result.recommendations.push({ title, reason, priority, evidence: [id] });
        if (html === undefined) {
          try {
            const res = await client.get(url);
            url = res.url;
            url.hash = '';
            attempt.finalUrl = url.href;
            if (inspected.has(url.href)) {
              attempt.outcome = 'already inspected';
              return;
            }
            seen.add(url.href);
            const status = observe('HTTP status', res.status);
            if (res.status < 200 || res.status >= 300) {
              attempt.outcome = 'HTTP ' + res.status;
              recommend(
                'Review the HTTP response',
                'The page returned HTTP ' +
                  res.status +
                  '. Verify that intended visitors and crawlers can access it.',
                status,
                'high',
              );
              return;
            }
            if (!/text\/html|application\/xhtml\+xml/i.test(res.headers.get('content-type') ?? '')) {
              attempt.outcome = 'non-HTML';
              observe('Non-HTML resource', res.headers.get('content-type'));
              return;
            }
            html = res.body;
            headerRobots = res.headers.get('x-robots-tag') ?? '';
          } catch (error) {
            budget.checkTime();
            if (error instanceof AuditLimit || (attempted === 1 && !sitemap)) throw error;
            observe(
              'Collection unavailable',
              error instanceof Error ? error.message : 'Unable to fetch page.',
              'collection-error',
            );
            return;
          }
        }
        await inspectPage(
          { html, url: url.href, context: ctx, method: args.html ? 'snapshot' : 'http' },
          result,
          args.pageRule,
        );
        const $ = load(html);
        const titles = $('title'),
          title = titles.first().text().trim();
        const ti = observe('Page title', title || null);
        if (!title || titles.length > 1)
          recommend(
            'Set one descriptive page title',
            'The snapshot contains ' + titles.length + ' title elements and needs one nonempty title.',
            ti,
          );
        const desc = $('meta[name="description" i]').attr('content')?.trim();
        const di = observe('Meta description', desc || null);
        if (!desc)
          recommend(
            'Review the search snippet',
            'This snapshot has no meta description. Add a concise summary if the page is intended for search.',
            di,
          );
        const headings = $('h1')
          .map((_i, e) => $(e).text().trim())
          .get()
          .filter(Boolean);
        const hi = observe('Primary headings', headings.length);
        if (!headings.length)
          recommend(
            'Identify the main topic in a heading',
            'The page has no nonempty H1. Check whether its primary topic is clear to a reader.',
            hi,
          );
        const canonical = $('link[rel~="canonical" i]');
        const ci = observe('Declared canonical', canonical.first().attr('href') || null);
        if (canonical.length > 1)
          recommend(
            'Resolve multiple canonical declarations',
            'The page declares several canonical links. Verify the intended indexed URL.',
            ci,
            'high',
          );
        const robots = [
          headerRobots,
          ...$('meta[name="robots" i],meta[name="googlebot" i]')
            .map((_i, e) => $(e).attr('content') ?? '')
            .get(),
        ]
          .filter(Boolean)
          .join(', ');
        const ri = observe('Indexing directives', robots || null);
        if (/\bnoindex\b|\bnone\b/i.test(robots))
          recommend(
            'Verify intended index exclusion',
            'A noindex or none directive is present. Confirm whether this page should appear in search.',
            ri,
            'high',
          );
        const blocks = $('script[type="application/ld+json" i]');
        let invalid = 0;
        blocks.each((_i, e) => {
          try {
            JSON.parse($(e).text());
          } catch {
            invalid++;
          }
        });
        observe('Structured data blocks', blocks.length);
        if (invalid) {
          const id = observe('Invalid JSON-LD blocks', invalid);
          recommend(
            'Repair invalid structured data',
            'Some JSON-LD could not be parsed. Validate the markup after the change.',
            id,
          );
        }
        observe('HTML language', $('html').attr('lang') || null);
        let base = url;
        try {
          base = new URL($('base[href]').first().attr('href') ?? url.href, url);
        } catch {}
        const internal = new Set<string>();
        $('a[href]').each((_i, e) => {
          try {
            const link = httpUrl(new URL($(e).attr('href')!, base).href);
            link.hash = '';
            if (matchesHost(link.hostname, domain)) {
              internal.add(link.href);
              if (!args.html && !seen.has(link.href)) {
                if (link.href.length > 2048) {
                  pageReasons.add('A discovered URL exceeded the URL length limit.');
                } else if (seen.size < 100) {
                  seen.add(link.href);
                  queue.push({ url: link, source: 'link', from: url.href });
                } else linkCandidatesLimited = true;
              }
            }
          } catch {}
        });
        observe('Internal link destinations', internal.size);
        attempt.outcome = 'inspected';
      };
      try {
        await inspect();
        if (args.html) return result;
        budget.checkTime();
        budget.append(result, collected);
        if (attempt.outcome === 'inspected') inspected.add(url.href);
      } catch (error) {
        if (!(error instanceof AuditLimit)) throw error;
        if (args.html) throw error;
        attempt.outcome = 'collection limit';
        pageReasons.add(error.message);
        break;
      }
    }
    if (!args.html) {
      const remaining = queue.filter(({ url }) => !inspected.has(url.href)).length;
      if (linkCandidatesLimited)
        pageReasons.add('The link discovery queue limit left additional links unqueued.');
      if (remaining && attempted >= args.maxPages) pageReasons.add('The page attempt limit left discovered URLs uninspected.');
      if (attempts.some((page) => !['inspected', 'already inspected'].includes(page.outcome)))
        pageReasons.add('One or more attempted pages could not be inspected as HTML.');
      if (sitemap) collected.observations.push(
        ...sitemap.documents,
        {
          kind: 'sitemap-coverage',
          label: 'Sitemap discovery coverage',
          url: start.href,
          value: !sitemap.read ? 'unavailable' : sitemap.reasons.size ? 'partial' : 'complete',
          details: {
            source: sitemap.source,
            configuredUrl: configured?.href,
            robotsDeclarations: sitemap.declaredCount,
            startingUrl: start.href,
            limits: sitemap.limits,
            documentsRead: sitemap.read,
            entriesConsidered: sitemap.candidates,
            skippedLocations: sitemap.skippedLocations,
            discoveredPages: [...sitemap.pages].map(([url, sitemapUrl]) => ({ url, sitemapUrl })),
            reasons: [...sitemap.reasons],
          },
        },
      );
      collected.observations.push(
        {
          kind: 'audit-coverage',
          label: 'Discovered pages inspected',
          url: start.href,
          value: inspected.size,
          details: {
            pageLimit: args.maxPages,
            inspectedUrls: [...inspected],
            attempts,
            remaining,
            reasons: [...pageReasons],
            limits,
            usage: budget.usage(),
          },
        },
      );
    }
    return collected;
  },
} satisfies ResearchPlugin;
