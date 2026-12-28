// SPDX-License-Identifier: Apache-2.0
// The journalists of the stand-in: a news search that finds made-up articles on any topic, and the bylines of articles
// read the way the server reads them. A topic of "nothing" finds no article. An article on gone.example.com is gone, one
// on quiet.test names no author, and the others come from a fixed list of made-up writers. Nothing is fetched.
import type { Journalist, Journalists, ToolboxRun } from '@ever-pinler/runtime-api-client/api';

interface Answer {
  status: number;
  value: unknown;
}

interface Article {
  url: string;
  headline: string;
  publishedAt: string;
  author?: { name: string; page: string };
}

const now = '2026-12-18T09:00:00Z';
const dana = { name: 'Dana Ortiz', page: 'https://daily.test/authors/dana-ortiz' };
const lee = { name: 'Lee Park', page: 'https://trade-news.example.com/people/lee-park' };

const articles: Article[] = [
  { url: 'https://daily.test/tech/cafes-read-hours', headline: 'Cafes read their opening hours', publishedAt: '2026-12-14', author: dana },
  { url: 'https://trade-news.example.com/2026/hours', headline: 'Opening hours go online', publishedAt: '2026-12-09', author: lee },
  { url: 'https://daily.test/food/menus-online', headline: 'Menus move online before the holidays', publishedAt: '2026-12-11', author: dana },
  { url: 'https://quiet.test/today', headline: 'Today in brief', publishedAt: '2026-12-10' },
  { url: 'https://gone.example.com/hours', headline: 'Hours, gone', publishedAt: '2026-12-08' },
];

const ok = (value: unknown): Answer => ({ status: 200, value });
const refused = (message: string): Answer => ({ status: 400, value: { message } });

/** A run of the news search job, ended at once: the made-up articles, or none for the topic "nothing". */
export function answerNewsSearch(body: unknown): Answer {
  const input = ((body ?? {}) as { input?: { query?: unknown } }).input ?? {};
  const topic = String(input.query ?? '');
  const found = topic === 'nothing' ? [] : articles;
  const rows = found.map((article) => ({ title: article.headline, url: article.url, source: new URL(article.url).hostname, publishedAt: article.publishedAt }));
  const run: ToolboxRun = {
    id: 'news-run-1',
    tool: 'news.search',
    service: 'news',
    job: 'search.news',
    input: input as never,
    key: 'own',
    calls: 1,
    cost: [],
    costUsd: 0.01,
    keepUntil: '2027-01-19T09:30:00Z',
    leftOut: [],
    nextTools: [],
    personal: false,
    raw: null as never,
    result: (found.length > 0 ? rows : null) as never,
    next: null as never,
    total: null as never,
    startedAt: now,
    finishedAt: now,
    state: found.length > 0 ? 'found' : 'nothing',
    tried: [],
  };
  return ok(run);
}

function hostOf(url: string): string {
  return new URL(url).hostname.replace(/^www\./, '');
}

/** The journalists of the articles given, gathered as the server gathers them. */
export function answerJournalists(method: string, body: unknown): Answer {
  if (method !== 'POST') return { status: 405, value: { message: 'Method not allowed.' } };
  const given = ((body ?? {}) as { urls?: unknown }).urls;
  const urls = [...new Set(Array.isArray(given) ? given.map(String) : [])];
  if (urls.length === 0) return refused('Give at least one article.');
  if (urls.some((url) => !url.startsWith('https://'))) return refused('Give each article as an https address.');
  if (urls.length > 20) return refused('Give at most 20 articles at once.');
  const journalists: Journalist[] = [];
  const unread: Journalists['unread'] = [];
  for (const url of urls) {
    const article = articles.find((one) => one.url === url);
    if (hostOf(url) === 'gone.example.com') {
      unread.push({ url, reason: 'gone' });
      continue;
    }
    if (!article?.author) {
      unread.push({ url, reason: 'no-author' });
      continue;
    }
    const written = { url, headline: article.headline, publishedAt: article.publishedAt };
    const known = journalists.find((one) => one.name === article.author?.name);
    if (known) known.articles.push(written);
    else journalists.push({ name: article.author.name, site: hostOf(url), authorUrl: article.author.page, articles: [written] });
  }
  journalists.sort((one, other) => other.articles.length - one.articles.length || one.name.localeCompare(other.name));
  const view: Journalists = { journalists, unread };
  return ok(view);
}
