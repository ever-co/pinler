import { z } from 'zod';
import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';

type Request = (path: string, body?: unknown) => Promise<CallToolResult>;

const pageUrl = z.string().trim().min(1).max(2048).describe('A public web address. A bare host name is read as https.');
const readOnly = { readOnlyHint: true, openWorldHint: true };
const offline = { readOnlyHint: true, openWorldHint: false };

// The free tools explain a refusal (a private address, a rate limit) in the response, and an agent needs that reason.
function refusal(response: Response, payload: unknown): Error {
  let message = 'The free tool returned HTTP ' + response.status + '.';
  const explained = typeof payload === 'object' && payload !== null && 'message' in payload;
  if (explained && typeof payload.message === 'string') message = payload.message;
  const retryAfter = response.headers.get('retry-after');
  if (retryAfter) message += ' Retry after ' + retryAfter + ' seconds.';
  return new Error(message);
}

export function publicToolRequest(api: string, token: string): Request {
  return async (path, body) => {
    const init: RequestInit = {
      method: 'GET',
      headers: { authorization: token, 'content-type': 'application/json' },
      redirect: 'error',
      // A site crawl for broken links can take the API up to 75 seconds.
      signal: AbortSignal.timeout(100_000),
    };
    if (body !== undefined) {
      init.method = 'POST';
      init.body = JSON.stringify(body);
    }
    const response = await fetch(api + path, init);
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) throw refusal(response, payload);
    return { content: [{ type: 'text', text: JSON.stringify(payload) }] };
  };
}

function query(path: string, values: Record<string, string | number | undefined>) {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(values)) {
    if (value !== undefined) search.set(key, String(value));
  }
  return '/public-tools/' + path + '?' + search;
}

const articleFields = z.object({
  type: z.enum(['Article', 'BlogPosting', 'NewsArticle']).optional(),
  headline: z.string().max(400).optional(),
  description: z.string().max(2000).optional(),
  url: z.string().max(2048).optional(),
  imageUrls: z.array(z.string().max(2048)).max(20).optional(),
  datePublished: z.string().max(40).optional(),
  dateModified: z.string().max(40).optional(),
  authors: z.array(z.object({ name: z.string().max(200).optional(), url: z.string().max(2048).optional(),
    type: z.enum(['Person', 'Organization']).optional() })).max(20).optional(),
  publisherName: z.string().max(200).optional(),
  publisherLogoUrl: z.string().max(2048).optional(),
}).strict();
const person = z.object({ name: z.string().max(200).optional(), url: z.string().max(2048).optional() });
const qaFields = z.object({
  question: z.object({ name: z.string().max(400).optional(), text: z.string().max(5000).optional(), answerCount: z.int().min(0).optional(),
    datePublished: z.string().max(40).optional(), author: person.optional() }),
  answers: z.array(z.object({ text: z.string().max(10000).optional(), upvoteCount: z.int().optional(), datePublished: z.string().max(40).optional(),
    url: z.string().max(2048).optional(), author: person.optional(), accepted: z.boolean().optional() })).max(50),
}).strict();
const faqFields = z.object({ items: z.array(z.object({ question: z.string().max(400), answer: z.string().max(5000) })).max(100) }).strict();

// Strict, so the union below picks the shape whose keys were sent.
// Free checks anyone can run on pinler.com. They need no project and spend no workspace allowance.
export function registerPublicTools(server: ToolRegistry, request: Request) {
  server.registerTool('list_public_tools', {
    description: 'List the free SEO checks, whether each is set up on this installation, and their rate limits.',
    inputSchema: {}, annotations: offline,
  }, () => request('/public-tools'));
  server.registerTool('get_crawler_identity', {
    description: "Read the user agent and robots.txt token of Pinler's crawler, and any addresses the operator publishes for it.",
    inputSchema: {}, annotations: offline,
  }, () => request('/public-tools/crawler'));
  server.registerTool('extract_page_outline', {
    description: 'Read the H1 to H6 outline of a public page as text, Markdown and HTML, with missing H1, several H1 and skipped levels flagged.',
    inputSchema: { url: pageUrl }, annotations: readOnly,
  }, ({ url }) => request(query('outline', { url })));
  server.registerTool('extract_sitemap_urls', {
    description: 'List page addresses from a sitemap or sitemap index, or from the sitemaps a site declares. Image entries are left out. Up to 5,000 addresses.',
    inputSchema: { url: pageUrl.describe('A sitemap address, or a site address to find its sitemaps.') }, annotations: readOnly,
  }, ({ url }) => request(query('sitemap-urls', { url })));
  server.registerTool('check_canonical', {
    description: 'Check the canonical declarations of a page and follow the canonical chain: several or conflicting tags, tags in the body, cross-site targets, loops, redirects, errors and noindex.',
    inputSchema: { url: pageUrl }, annotations: readOnly,
  }, ({ url }) => request(query('canonical', { url })));
  server.registerTool('check_broken_links', {
    description: 'Check the links on one page, or crawl up to 10 pages of a site within robots.txt and check their links. Reports broken, redirected and blocked links and where each appears.',
    inputSchema: { url: pageUrl, scope: z.enum(['page', 'site']).optional(), pages: z.int().min(1).max(10).optional() },
    annotations: readOnly,
  }, ({ url, scope, pages }) => request(query('broken-links', { url, scope, pages })));
  server.registerTool('check_robots_txt', {
    description: 'Validate a robots.txt, from its text or from a site address, and test which crawlers may fetch which paths.',
    inputSchema: {
      text: z.string().max(512000).optional(), url: z.string().max(2048).optional(),
      paths: z.array(z.string().max(2048)).max(20).optional(), crawlers: z.array(z.string().min(1).max(80)).max(20).optional(),
    },
    annotations: readOnly,
  }, (input) => request('/public-tools/robots-txt', input));
  server.registerTool('build_structured_data', {
    description: 'Build JSON-LD and list missing or invalid fields. kind article: Article, BlogPosting or NewsArticle with headline, dates, ' +
      'images, authors and publisher. kind faq: FAQPage from question and answer pairs. kind qa: QAPage for one question with its answers.',
    inputSchema: { kind: z.enum(['article', 'faq', 'qa']), fields: z.union([articleFields, faqFields, qaFields]) },
    annotations: offline,
  }, (input) => request('/public-tools/structured-data', input));
  server.registerTool('analyze_readability', {
    description: 'Score English text with the Flesch-Kincaid grade and reading ease, and list long sentences and tips.',
    inputSchema: { text: z.string().min(1).max(100000) }, annotations: offline,
  }, ({ text }) => request('/public-tools/readability', { text }));
  server.registerTool('suggest_titles', {
    description: "Suggest title tags for a keyword with the operator's writing model. Unavailable until the operator sets one up.",
    inputSchema: {
      keyword: z.string().trim().min(1).max(80),
      tone: z.enum(['informative', 'question', 'how-to', 'list', 'commercial', 'comparison']).optional(),
      audience: z.string().max(80).optional(),
    },
    annotations: { readOnlyHint: true, openWorldHint: false },
  }, (input) => request('/public-tools/title-ideas', input));
  server.registerTool('suggest_meta_descriptions', {
    description: "Suggest meta descriptions of 120 to 155 characters for a page with the operator's writing model. Unavailable until the operator sets one up.",
    inputSchema: { title: z.string().trim().min(1).max(120), keywords: z.string().max(160).optional(), summary: z.string().max(1000).optional() },
    annotations: { readOnlyHint: true, openWorldHint: false },
  }, (input) => request('/public-tools/meta-descriptions', input));
  server.registerTool('check_keyword_difficulty', {
    description: "Read difficulty (0 to 100), search volume and competition for up to 10 keywords with the operator's keyword data account.",
    inputSchema: {
      keywords: z.array(z.string().trim().min(1).max(80)).min(1).max(10),
      market: z.string().regex(/^[A-Z]{2}$/).optional(),
      language: z.string().regex(/^[a-z]{2}$/).optional(),
    },
    annotations: { readOnlyHint: true, openWorldHint: false },
  }, (input) => request('/public-tools/keyword-difficulty', input));
}
