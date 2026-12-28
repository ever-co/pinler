// SPDX-License-Identifier: Apache-2.0
// The articles of the stand-in: drafts, their checks, their versions and their approval, worked out in short as the
// server does. Every text is made up.
import { createHash } from 'node:crypto';
import type {
  ArticleBrief,
  ArticleCheck,
  ArticleDraftInput,
  ArticleToolInput,
  ArticleUpdateInput,
  ArticleVersion,
  ContentArticle,
  ContentArticleChange,
  ContentHeadline,
  ContentSettings,
  RestoreArticleInput,
  WriteArticleToolInput,
} from '@ever-pinler/runtime-api-client/api';
import { type Asked, calculator, doneTool, failedTool, once, toolJob, writingPrice } from './content-writing.ts';

interface Found {
  status: number;
  value: unknown;
  /** The policy of a page the answer is, in place of data. */
  policy?: string;
}

interface Saved {
  article: ContentArticle;
  /** Newest first. */
  versions: ArticleVersion[];
  /** The texts a person approved, by their hash, with the time. */
  approvals: Map<string, string>;
}

/** What the articles of a project need to know of it. */
export interface Shelf {
  settings: ContentSettings;
  headlines: ContentHeadline[];
  /** The one that changed last stands first. */
  articles: Saved[];
  asked: Asked;
}

type Written = Pick<ContentArticle, 'title' | 'slug' | 'metaDescription' | 'markdown' | 'sources' | 'tool'>;

const now = '2026-12-20T09:30:00.000Z';
const mostSources = 50;

const ok = (value: unknown, status = 200): Found => ({ status, value });
const refusal = (status: number, code: string, message: string): Found => ({ status, value: { status, code, message } });

let made = 0;

/** An identifier in the form of the server's. */
function nextId() {
  made += 1;
  return `00000000-0000-4000-9000-${String(made).padStart(12, '0')}`;
}

const wordsIn = (markdown: string) => markdown.split(/\s+/).filter(Boolean).length;

const hashOf = ({ title, slug, metaDescription, markdown, sources, tool }: Written) =>
  createHash('sha256').update(JSON.stringify([title, slug, metaDescription, markdown, sources, tool])).digest('hex');

const callsOut = 'The mini-tool calls the network (fetch), which its frame blocks. A tool works only with what the visitor enters.';

function checksOf(settings: ContentSettings, { title, metaDescription, markdown, tool }: Written): ArticleCheck[] {
  const blocking = (code: string, message: string) => ({ code, severity: 'blocking', message }) as const;
  const warning = (code: string, message: string) => ({ code, severity: 'warning', message }) as const;
  const published = `${title}\n${markdown}`.toLowerCase();
  const named = settings.excludedCompetitors.filter((name) => published.includes(name.toLowerCase()));
  const checks: ArticleCheck[] = named.map((name) =>
    blocking('excluded-competitor', `Mentions "${name}", which the content settings exclude.`),
  );
  const meta = metaDescription.length;
  const isShort = meta > 0 && (meta < 70 || meta > 160);
  if (meta === 0) checks.push(blocking('missing-meta-description', 'Write a meta description. Search results show it under the title.'));
  if (isShort) checks.push(warning('meta-description-length', `The meta description has ${meta} characters. Results show about 70 to 160.`));
  if (tool?.html.includes('fetch(')) checks.push(blocking('tool-network', callsOut));
  const words = wordsIn(markdown);
  if (words < 300) checks.push(warning('short-article', `The article has only ${words} words.`));
  return checks;
}

const isHeld = ({ severity }: ArticleCheck) => severity === 'blocking';

const toolPolicy = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'";
const toolPage = (html: string) => `<!doctype html><html><head><meta charset="utf-8"></head><body>${html}</body></html>`;

/** Puts a text into the article as its newest version. */
function saveVersion(shelf: Shelf, saved: Saved, written: Written, origin: ContentArticle['origin'], revision: number) {
  const checks = checksOf(shelf.settings, written);
  const contentHash = hashOf(written);
  const blocking = checks.filter(isHeld).length;
  const facts = { ...written, origin, revision, contentHash, wordCount: wordsIn(written.markdown) };
  const sameTool = saved.versions.filter(({ tool }) => written.tool && JSON.stringify(tool) === JSON.stringify(written.tool));
  const toolOrigin = sameTool.at(-1)?.origin ?? origin;
  const jsonLd = { '@context': 'https://schema.org', '@type': 'BlogPosting', headline: written.title, wordCount: facts.wordCount };
  Object.assign(saved.article, facts, {
    checks,
    blocking,
    warnings: checks.length - blocking,
    state: 'draft',
    approvedAt: null,
    approvedHash: null,
    jsonLd,
    toolTitle: written.tool?.title ?? null,
    toolOrigin: written.tool ? toolOrigin : null,
    toolCharacters: written.tool?.html.length ?? null,
    toolPage: written.tool ? toolPage(written.tool.html) : null,
    updatedAt: now,
  });
  const version = { ...facts, id: nextId(), articleId: saved.article.id, cover: null, toolTitle: written.tool?.title ?? null, createdAt: now };
  saved.versions.unshift(version);
}

/** The article of a headline, with its first version. The headline counts as written. */
export function putArticle(shelf: Shelf, headline: ContentHeadline, written: Partial<Written>, origin: ContentArticle['origin']): Saved {
  const article = {
    id: nextId(),
    projectId: headline.projectId,
    headlineId: headline.id,
    headline,
    language: 'en',
    cover: null,
    toolWriting: null,
    publishedAt: null,
    publishedRevision: null,
    createdAt: now,
  } as unknown as ContentArticle;
  const saved: Saved = { article, versions: [], approvals: new Map() };
  const text: Written = { title: headline.headline, slug: headline.slug, metaDescription: '', markdown: '', sources: [], tool: null, ...written };
  saveVersion(shelf, saved, text, origin, 1);
  Object.assign(headline, { state: 'written', writing: null });
  shelf.articles.unshift(saved);
  return saved;
}

function submit(shelf: Shelf, headline: ContentHeadline, { origin, ...draft }: ArticleDraftInput): Found {
  const canGetOne = headline.state === 'scheduled' || headline.state === 'writing';
  const sentence = `Only a scheduled headline can get an article. This one is ${headline.state}.`;
  if (!canGetOne) return refusal(409, 'headline_not_scheduled', sentence);
  const isTaken = shelf.articles.some(({ article }) => article.slug === draft.slug);
  if (isTaken) return refusal(409, 'slug_taken', 'Another article already uses this slug.');
  return ok(putArticle(shelf, headline, draft, origin ?? 'manual').article, 201);
}

function briefOf({ settings }: Shelf, headline: ContentHeadline): Pick<ArticleBrief, 'headline' | 'instructions'> {
  const reader = settings.audience ? `Write in en for ${settings.audience}.` : 'Write in en.';
  const instructions = [
    reader.replace('..', '.'),
    'The title is the page heading. Use ## for sections and keep the title within 60 characters.',
    'Write a meta description of 70 to 160 characters.',
    'Link the source of every figure in its paragraph, or list the sources.',
  ];
  if (settings.excludedCompetitors.length > 0) instructions.push(`Never name ${settings.excludedCompetitors.join(', ')}.`);
  if (settings.avoid.length > 0) instructions.push(`Stay away from ${settings.avoid.join(', ')}.`);
  return { headline, instructions };
}

/** The two operations of a headline that belong to its article, or nothing for another one. */
export function answerArticleOf(shelf: Shelf, headline: ContentHeadline, method: string, action: string | undefined, body: unknown) {
  if (action === 'brief' && method === 'GET') return ok(briefOf(shelf, headline));
  if (action === 'article' && method === 'POST') return submit(shelf, headline, body as ArticleDraftInput);
  return undefined;
}

type Change = Omit<ArticleUpdateInput, 'origin'> & { origin?: ContentArticle['origin']; tool?: ContentArticle['tool'] };

function update(shelf: Shelf, saved: Saved, { revision, origin, ...changes }: Change): Found {
  const { article } = saved;
  const sentence = `The article changed since revision ${revision}. Read it again.`;
  if (revision !== article.revision) return refusal(409, 'article_changed', sentence);
  const { title, slug, metaDescription, markdown, sources, tool } = article;
  const next = { title, slug, metaDescription, markdown, sources, tool, ...changes };
  if (next.sources.length > mostSources) return refusal(422, 'invalid', 'A list holds at most 50 entries.');
  const isTaken = shelf.articles.some((other) => other !== saved && other.article.slug === next.slug);
  if (isTaken) return refusal(409, 'slug_taken', 'Another article already uses this slug.');
  if (hashOf(next) === article.contentHash) return ok(afterChange(article, null));
  saveVersion(shelf, saved, next, origin ?? 'manual', article.revision + 1);
  shelf.articles.splice(shelf.articles.indexOf(saved), 1);
  shelf.articles.unshift(saved);
  return ok(afterChange(article, revision));
}

const afterChange = (article: ContentArticle, previousRevision: number | null): ContentArticleChange => ({ ...article, previousRevision });

/** An earlier version becomes the newest one, with the approval exactly this text had while no check holds it. */
function restore(shelf: Shelf, saved: Saved, { version, revision }: RestoreArticleInput): Found {
  const earlier = saved.versions.find((one) => one.revision === version);
  if (!earlier) return refusal(404, 'not_found', 'Version was not found.');
  const { title, slug, metaDescription, markdown, sources, tool, origin } = earlier;
  const answer = update(shelf, saved, { revision, origin, title, slug, metaDescription, markdown, sources, tool });
  const { article, approvals } = saved;
  const approvedAt = approvals.get(article.contentHash);
  if (answer.status !== 200 || !approvedAt || article.blocking > 0) return answer;
  Object.assign(article, { state: 'approved', approvedAt, approvedHash: article.contentHash });
  return ok(afterChange(article, revision));
}

function approve({ settings }: Shelf, { article, approvals }: Saved, contentHash: string): Found {
  if (article.approvedHash === contentHash) return ok(article);
  const changed = 'The article changed since you read it. Read it again and approve what you read.';
  if (article.contentHash !== contentHash) return refusal(409, 'article_changed', changed);
  const checks = checksOf(settings, article);
  const holds = checks.filter(isHeld);
  Object.assign(article, { checks, blocking: holds.length, warnings: checks.length - holds.length });
  if (holds.length > 0) return refusal(409, 'article_held', `Fix these first: ${holds.map(({ message }) => message).join(' ')}`);
  approvals.set(contentHash, now);
  Object.assign(article, { state: 'approved', approvedAt: now, approvedHash: contentHash });
  return ok(article);
}

// ---- The mini-tool of an article

const noTool = 'The article has no mini-tool to show. One with a check marked to fix runs once it is fixed.';
const isBusy = 'Pinler is already writing a mini-tool for this article. Read the article to follow it, and ask again once it is done or failed.';
const isUnderway = ({ toolWriting }: ContentArticle) => toolWriting?.state === 'queued' || toolWriting?.state === 'running';

function openTool({ article }: Saved, revision: number): Found {
  const changed = `The article changed since revision ${revision}. Read it again.`;
  if (article.revision !== revision) return refusal(409, 'article_changed', changed);
  const isStopped = article.checks.some((check) => isHeld(check) && check.code.startsWith('tool-'));
  if (!article.toolPage || isStopped) return refusal(404, 'not_found', noTool);
  return { status: 200, value: article.toolPage, policy: `${toolPolicy}; sandbox allow-scripts; frame-ancestors 'self'` };
}

function writeTool(shelf: Shelf, { article }: Saved, input: WriteArticleToolInput, key: string | undefined): Found {
  const known = key !== undefined && shelf.asked.has(key);
  if (!known && isUnderway(article)) return refusal(409, 'tool_being_written', isBusy);
  const job = once(shelf.asked, key, () => {
    article.toolWriting = toolJob(article.id, article.revision, input);
    return article.toolWriting;
  });
  return ok(job, 202);
}

function answerTool(shelf: Shelf, saved: Saved, call: { method: string; part: string; query: URLSearchParams; body: unknown; key: string | undefined }): Found {
  const { method, part, query, body, key } = call;
  const revision = Number(query.get('revision') ?? 0);
  if (part === 'page') return openTool(saved, revision);
  if (part === 'price') return ok(writingPrice(query.get('writerId') ?? '', query.get('description') ?? ''));
  if (part === 'write') return writeTool(shelf, saved, body as WriteArticleToolInput, key);
  if (method === 'DELETE') return update(shelf, saved, { revision, tool: null });
  const { title, html, height, revision: read, origin } = body as ArticleToolInput;
  return update(shelf, saved, { revision: read, origin, tool: { title, html, height: height ?? 480 } });
}

/** The mini-tools under way end: each stands in a new version, or it failed. */
export function endToolWriting(shelf: Shelf, hasFailed: boolean) {
  for (const saved of shelf.articles.filter(({ article }) => isUnderway(article))) {
    const { article } = saved;
    const job = article.toolWriting;
    if (!job) continue;
    if (!hasFailed) {
      const tool = { title: 'Made-up tip calculator', html: calculator, height: job.height ?? 300 };
      update(shelf, saved, { revision: article.revision, origin: 'pinler', tool });
    }
    article.toolWriting = hasFailed ? failedTool(job) : doneTool(job, article.revision);
  }
}

const pageOf = <Item>(items: Item[], query: URLSearchParams) => {
  const offset = Number(query.get('offset') ?? 0);
  return items.slice(offset, offset + Number(query.get('limit') ?? 50));
};

export function answerArticles(shelf: Shelf, method: string, rest: string, query: URLSearchParams, body: unknown, key?: string): Found {
  if (!rest) return ok(pageOf(shelf.articles, query).map(({ article }) => article));
  const [id, action, part = ''] = rest.split('/');
  const saved = shelf.articles.find(({ article }) => article.id === id);
  if (!saved) return refusal(404, 'not_found', 'Article was not found.');
  if (action === 'tool') return answerTool(shelf, saved, { method, part, query, body, key });
  if (method === 'PATCH') return update(shelf, saved, body as ArticleUpdateInput);
  if (action === 'approve') return approve(shelf, saved, (body as { contentHash: string }).contentHash);
  if (action === 'restore') return restore(shelf, saved, body as RestoreArticleInput);
  if (action === 'versions') return ok(pageOf(saved.versions, query));
  return ok(saved.article);
}

// ---- The made-up articles of a plan in use

const body = (opening: string) =>
  [
    opening,
    '## What it costs',
    'An empty chair for half an hour is half an hour nobody pays for. Count the missed visits of one month before you change anything.',
    '## What to try first',
    '- Send a reminder the day before.\n- Offer the free time to the waiting list.\n- Say in the booking what happens when somebody does not come.',
    'Try one of them for a month, count again, and keep what helped.',
  ].join('\n\n');

const meta = 'What small hair salons can do about empty chairs: reminders, a waiting list, and hours that match when clients want to come.';

/** Three articles: one with an earlier version, one that a check holds, and one that is approved. */
export function withArticles(shelf: Shelf, headlines: ContentHeadline[]) {
  const [reminders, waitingList, hours] = headlines;
  if (!reminders || !waitingList || !hours) return;
  const approved = putArticle(shelf, reminders, { metaDescription: meta, markdown: body('A reminder works when a client can answer it.') }, 'agent');
  approve(shelf, approved, approved.article.contentHash);
  putArticle(shelf, waitingList, { markdown: body('Acme Booking has a waiting list, and so has a sheet of paper.') }, 'agent');
  const opening = 'Most empty chairs stand empty at the same hours every week.';
  const edited = putArticle(shelf, hours, { metaDescription: meta, markdown: body('Many chairs are empty.') }, 'agent');
  const sources = ['https://news.example.com/salon-hours', 'https://partner.example/opening-hours'];
  const { title, slug, metaDescription } = edited.article;
  saveVersion(shelf, edited, { title, slug, metaDescription, markdown: body(opening), sources, tool: null }, 'manual', 2);
}
