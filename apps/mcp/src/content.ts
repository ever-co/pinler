import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';

type Request = (path: string, body?: unknown, key?: string, method?: 'PUT' | 'PATCH' | 'DELETE') => Promise<CallToolResult>;

const projectId = z.uuid();
const headlineId = z.uuid();
const page = {
  limit: z.number().int().min(1).max(200).optional(),
  offset: z.number().int().min(0).max(2147483647).optional(),
};
const headlineStates = ['suggested', 'scheduled', 'declined', 'writing', 'written'] as const;
const slug = z.string().min(1).max(100).regex(/^[a-z0-9]+(?:-[a-z0-9]+)*$/);
const topics = z.array(z.string().trim().min(1).max(120)).max(50);

function query(values: Record<string, string | number | undefined>) {
  const params = new URLSearchParams();
  for (const [name, value] of Object.entries(values)) {
    if (value !== undefined) params.set(name, String(value));
  }
  const text = params.toString();
  return text ? '?' + text : '';
}

export function registerContent(server: ToolRegistry, request: Request) {
  const content = (id: string) => '/projects/' + id + '/content';
  const headline = (id: string, item: string) => content(id) + '/headlines/' + item;
  server.registerTool(
    'get_content_settings',
    {
      description:
        'Read who the articles are for, what they cover and avoid, the competitors they never name, and how many are written per day, week or month.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(content(id) + '/settings'),
  );
  server.registerTool(
    'save_content_settings',
    {
      description:
        'Save the content settings. Fields left out keep their value. A pace of 0 writes nothing on its own. Autopilot sends new suggestions straight to the queue.',
      inputSchema: {
        projectId,
        audience: z.string().trim().max(2000).optional(),
        cover: topics.optional(),
        avoid: topics.optional().describe('Topics no headline may mention.'),
        excludedCompetitors: z.array(z.string().trim().min(1).max(253)).max(50).optional()
          .describe('Names and domains no headline may mention.'),
        language: z.string().regex(/^[a-z]{2,3}(-[A-Z]{2})?$/).nullable().optional(),
        paceCount: z.number().int().min(0).max(100).optional(),
        pacePeriod: z.enum(['day', 'week', 'month']).optional(),
        autopilot: z.boolean().optional(),
        nofollowExternalLinks: z.boolean().optional()
          .describe('Mark links to other sites nofollow in the article HTML. Links to the project domain stay followed.'),
        followedDomains: z.array(z.string().trim().min(1).max(253)).max(50).optional()
          .describe('Domains whose links stay followed when nofollowExternalLinks is on, subdomains included.'),
        linkRefreshDays: z.union([z.literal(0), z.literal(7), z.literal(30)]).optional()
          .describe('Read the sitemaps and Search Console for pages to link to every 7 or 30 days, starting now. 0 reads them only on request.'),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, ...settings }) => request(content(id) + '/settings', settings, undefined, 'PUT'),
  );
  server.registerTool(
    'add_content_headlines',
    {
      description:
        'Add up to 100 headlines to the writing queue. Each one is checked alone: duplicates, year variants of a queued headline, avoided topics and excluded competitors come back skipped with a reason.',
      inputSchema: {
        projectId,
        headlines: z.array(z.object({
          headline: z.string().trim().min(1).max(160),
          slug: slug.optional().describe('Made from the headline when left out.'),
          brief: z.string().max(5000).nullable().optional().describe('Instructions for the writer.'),
          keyword: z.string().max(200).nullable().optional(),
        })).min(1).max(100),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, headlines }) => request(content(id) + '/headlines', { headlines }),
  );
  server.registerTool(
    'suggest_content_headlines',
    {
      description:
        'Suggest headlines from the latest completed keyword and keyword gap research, best opportunity first. A query already planned, written or declined is never suggested again. With autopilot on they go straight to the queue; otherwise show them to the person to schedule or decline.',
      inputSchema: { projectId, limit: z.number().int().min(1).max(50).optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, limit }) => request(content(id) + '/suggestions', { limit }),
  );
  server.registerTool(
    'list_content_headlines',
    {
      description: 'List headlines, most recently changed first, optionally in one state.',
      inputSchema: { projectId, state: z.enum(headlineStates).optional(), ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, state, limit, offset }) => request(content(id) + '/headlines' + query({ state, limit, offset })),
  );
  server.registerTool(
    'get_content_queue',
    {
      description:
        'Read the writing queue in the order articles will be written, with the pace and how many headlines are in each state.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) => request(content(id) + '/queue' + query({ limit, offset })),
  );
  server.registerTool(
    'get_content_headline',
    {
      description: 'Read one headline with its brief and the research it was suggested from.',
      inputSchema: { projectId, headlineId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, headlineId: item }) => request(headline(id, item)),
  );
  server.registerTool(
    'update_content_headline',
    {
      description:
        'Reword, change the slug, write the brief or prioritize a suggested or scheduled headline. A prioritized headline is written before the others. A null brief clears it.',
      inputSchema: {
        projectId,
        headlineId,
        headline: z.string().trim().min(1).max(160).optional(),
        slug: slug.optional(),
        brief: z.string().max(5000).nullable().optional(),
        prioritized: z.boolean().optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, headlineId: item, ...body }) => request(headline(id, item), body, undefined, 'PATCH'),
  );
  server.registerTool(
    'schedule_content_headline',
    {
      description: 'Put a suggested or declined headline in the writing queue.',
      inputSchema: { projectId, headlineId },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, headlineId: item }) => request(headline(id, item) + '/schedule', {}),
  );
  server.registerTool(
    'decline_content_headline',
    {
      description: 'Take a suggested or scheduled headline out of the plan. It can be scheduled again later.',
      inputSchema: { projectId, headlineId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, headlineId: item }) => request(headline(id, item) + '/decline', {}),
  );
  registerArticles(server, request);
  registerWriting(server, request);
  registerPublishing(server, request);
  registerWebhooks(server, request);
  registerSite(server, request);
  registerRepository(server, request);
  registerCms(server, request);
  registerLinks(server, request);
  registerCovers(server, request);
  registerVideos(server, request);
  registerNews(server, request);
  registerPageSets(server, request);
  registerExport(server, request);
}

function registerNews(server: ToolRegistry, request: Request) {
  const content = (id: string) => '/projects/' + id + '/content';
  server.registerTool(
    'list_news_options',
    {
      description:
        'List the stories a finished news search found, with publisher and date. Start the search with run_research, the news capability of a provider that has it and a query, then follow it with get_run until it completes. A story whose excludedCompetitor is set names a competitor the person excluded: never offer it. A story with a headlineId is already planned.',
      inputSchema: { projectId, runId: z.uuid() },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, runId }) => request(content(id) + '/news-options' + query({ run: runId })),
  );
  server.registerTool(
    'get_transcript_option',
    {
      description:
        'Read the video a finished video reading holds, before planning an article about it. Start the reading with run_research, the transcript capability of a provider that has it and the video address, then follow it with get_run until it completes; what the video says is in the observations of that run. When excludedCompetitor is set, the video names a competitor the person excluded: never plan it. A headlineId means the video is already planned.',
      inputSchema: { projectId, runId: z.uuid() },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, runId }) => request(content(id) + '/transcript-options' + query({ run: runId })),
  );
  server.registerTool(
    'add_sourced_headline',
    {
      description:
        'Plan an article about one story of a finished news search, or about the video of a finished video reading. The headline goes to the writing queue with the story or video as its source. When it is written, the writer reads the story page and must link it, or reads what the video says and must show the video. Give the url exactly as list_news_options or get_transcript_option returned it. The headline defaults to the story or video title.',
      inputSchema: {
        projectId,
        runId: z.uuid(),
        url: z.url({ protocol: /^https?$/ }).max(2048),
        headline: z.string().trim().min(1).max(160).optional(),
        brief: z.string().max(5000).optional().describe('Instructions for the writer.'),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, runId, url, headline, brief }) =>
      request(content(id) + '/sourced-headlines', { run: runId, url, headline, brief }),
  );
}

function registerPageSets(server: ToolRegistry, request: Request) {
  const sets = (id: string) => '/projects/' + id + '/content/page-sets';
  const set = (id: string, item: string) => sets(id) + '/' + item;
  const setId = z.uuid();
  const field = z.object({
    name: z.string().regex(/^[a-z][a-z0-9_]{0,39}$/).describe('The name templates use, such as city in {{city}}.'),
    label: z.string().trim().min(1).max(80).optional(),
    type: z.enum(['text', 'number', 'url', 'list']).optional().describe('Defaults to text. A list holds texts.'),
    required: z.boolean().optional(),
  });
  const templates = {
    headlineTemplate: z.string().min(1).max(300),
    metaTemplate: z.string().max(500),
    bodyTemplate: z.string().min(1).max(100000).describe('Markdown with template tags.'),
  };
  const value = z.union([z.string(), z.number(), z.array(z.string())]);
  server.registerTool(
    'list_page_sets',
    {
      description: 'List the page sets of a project. A page set makes one article per row of values from its templates, for pages that share one shape, such as one page per city or per integration.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(sets(id)),
  );
  server.registerTool(
    'create_page_set',
    {
      description: 'Create a page set. Templates name fields with {{field}}, repeat a list field with {{#each field}}...{{this}}...{{/each}} and keep a part only when a field has a value with {{#if field}}...{{/if}}. The page template is Markdown. Preview a page with preview_page before adding many rows.',
      inputSchema: { projectId, name: z.string().trim().min(1).max(120), fields: z.array(field).min(1).max(20),
        ...templates, metaTemplate: templates.metaTemplate.optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, ...body }) => request(sets(id), body),
  );
  server.registerTool(
    'get_page_set',
    {
      description: 'Read a page set with its fields, templates, and how many rows have their article.',
      inputSchema: { projectId, setId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, setId: item }) => request(set(id, item)),
  );
  server.registerTool(
    'update_page_set',
    {
      description: 'Change the name, fields or templates of a page set. Articles already made keep their text.',
      inputSchema: { projectId, setId, name: z.string().trim().min(1).max(120).optional(),
        fields: z.array(field).min(1).max(20).optional(), headlineTemplate: templates.headlineTemplate.optional(),
        metaTemplate: templates.metaTemplate.optional(), bodyTemplate: templates.bodyTemplate.optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, setId: item, ...body }) => request(set(id, item), body, undefined, 'PATCH'),
  );
  server.registerTool(
    'delete_page_set',
    {
      description: 'Delete a page set and its rows. The articles it made stay. Ask the person first.',
      inputSchema: { projectId, setId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, setId: item }) => request(set(id, item), undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'list_page_rows',
    {
      description: 'List the rows of a page set in the order they were added, each with the article made from it, if any.',
      inputSchema: { projectId, setId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, setId: item, limit, offset }) => request(set(id, item) + '/rows' + query({ limit, offset })),
  );
  server.registerTool(
    'add_page_rows',
    {
      description: 'Add up to 200 rows to a page set, each an object of field names and values, for example data you collected. A row that does not fit the fields is skipped with the reason. A page set holds at most 1,000 rows.',
      inputSchema: { projectId, setId, rows: z.array(z.record(z.string(), value)).min(1).max(200) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, setId: item, rows }) => request(set(id, item) + '/rows', { rows }),
  );
  server.registerTool(
    'delete_page_row',
    {
      description: 'Delete one row of a page set. The article made from it stays.',
      inputSchema: { projectId, setId, rowId: z.uuid() },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, setId: item, rowId }) => request(set(id, item) + '/rows/' + rowId, undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'preview_page',
    {
      description: 'Render one page of a page set from the given values without storing anything: headline, slug, meta description, Markdown, why the headline would be refused, and the checks the article would get.',
      inputSchema: { projectId, setId, values: z.record(z.string(), value) },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, setId: item, values }) => request(set(id, item) + '/preview', { values }),
  );
  server.registerTool(
    'make_pages',
    {
      description: 'Make the article of each row of a page set that has none yet, at most 200 per call; call again while summary.remaining is above zero and rows were made. The articles wait for the person to approve them. Pass rows to make only some rows.',
      inputSchema: { projectId, setId, rows: z.array(z.uuid()).min(1).max(200).optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, setId: item, rows }) => request(set(id, item) + '/pages', { rows }),
  );
}

function registerWriting(server: ToolRegistry, request: Request) {
  const headline = (id: string, item: string) => '/projects/' + id + '/content/headlines/' + item;
  server.registerTool(
    'list_content_writers',
    {
      description:
        'List the writing models Pinler can write articles with, and whether this workspace connected each one with its own key. A person connects a model in the settings of Pinler.',
      inputSchema: {},
      annotations: { readOnlyHint: true },
    },
    () => request('/writers'),
  );
  server.registerTool(
    'write_content_article',
    {
      description:
        'Ask Pinler to write the article for a scheduled headline with a connected writing model. It spends tokens on the workspace account, so ask the person first. It runs in the background: follow it with get_content_writing. The article arrives as a draft with its checks, ready for the person to review.',
      inputSchema: { projectId, headlineId, writerId: z.string().regex(/^[a-z][a-z0-9-]{1,63}$/) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id, headlineId: item, writerId }) => request(headline(id, item) + '/write', { writerId }),
  );
  server.registerTool(
    'get_content_writing',
    {
      description:
        'Read how Pinler is writing a headline: queued, running, done with the id of the draft, or failed with the reason and the headline back in the queue.',
      inputSchema: { projectId, headlineId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, headlineId: item }) => request(headline(id, item) + '/writing'),
  );
}

const articleId = z.uuid();
const articleStates = ['draft', 'approved'] as const;
const contentHash = z.string().regex(/^[a-f0-9]{64}$/);
const articleFields = {
  title: z.string().trim().min(1).max(160).optional(),
  slug: slug.optional(),
  sources: z.array(z.url({ protocol: /^https?$/ }).max(2048)).max(50).optional()
    .describe('HTTP or HTTPS pages the article relies on. A figure needs its source linked in its paragraph or listed here.'),
};

function registerArticles(server: ToolRegistry, request: Request) {
  const content = (id: string) => '/projects/' + id + '/content';
  const article = (id: string, item: string) => content(id) + '/articles/' + item;
  server.registerTool(
    'get_article_brief',
    {
      description:
        'Read everything an article for a headline must follow before writing it: the query and its evidence, the audience, what to cover and avoid, the competitors never to name, the meta description length and plain instructions.',
      inputSchema: { projectId, headlineId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, headlineId: item }) => request(content(id) + '/headlines/' + item + '/brief'),
  );
  server.registerTool(
    'submit_article_draft',
    {
      description:
        'Hand Pinler the article you wrote for a scheduled headline, in Markdown with the title as the page heading and ## sections. Pinler stores it as a draft, runs its checks and marks the headline written. Show the checks to the person; blocking ones must be fixed before approval.',
      inputSchema: {
        projectId,
        headlineId,
        ...articleFields,
        metaDescription: z.string().trim().max(320),
        markdown: z.string().min(1).max(200000),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, headlineId: item, ...draft }) =>
      request(content(id) + '/headlines/' + item + '/article', { ...draft, origin: 'agent' }),
  );
  server.registerTool(
    'list_content_articles',
    {
      description: 'List the articles, latest change first, with how many blocking checks and warnings each has.',
      inputSchema: { projectId, state: z.enum(articleStates).optional(), ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, state, limit, offset }) => request(content(id) + '/articles' + query({ state, limit, offset })),
  );
  server.registerTool(
    'get_content_article',
    {
      description: 'Read an article with its Markdown body, its checks, its content hash and its structured data. toolWriting says where Pinler\'s writing of its mini-tool stands.',
      inputSchema: { projectId, articleId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, articleId: item }) => request(article(id, item)),
  );
  server.registerTool(
    'update_content_article',
    {
      description:
        'Save a new version of an article. Give the revision you read; fields left out keep their value. A change runs the checks again and returns the article to draft, so the person approves it again.',
      inputSchema: {
        projectId,
        articleId,
        revision: z.number().int().min(1),
        ...articleFields,
        metaDescription: z.string().trim().max(320).optional(),
        markdown: z.string().min(1).max(200000).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, articleId: item, ...changes }) =>
      request(article(id, item), { ...changes, origin: 'agent' }, undefined, 'PATCH'),
  );
  server.registerTool(
    'list_content_article_versions',
    {
      description: 'List the saved versions of an article, newest first, with who wrote each one.',
      inputSchema: { projectId, articleId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, articleId: item, limit, offset }) =>
      request(article(id, item) + '/versions' + query({ limit, offset })),
  );
  server.registerTool(
    'get_content_article_version',
    {
      description: 'Read one saved version of an article with its body.',
      inputSchema: { projectId, articleId, revision: z.number().int().min(1) },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, articleId: item, revision }) => request(article(id, item) + '/versions/' + revision),
  );
  server.registerTool(
    'approve_content_article',
    {
      description:
        'Approve an article only after the person has read it and said yes. Send the content hash of the version they read. A blocking check or a newer version refuses the approval with the reason.',
      inputSchema: { projectId, articleId, contentHash },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, articleId: item, contentHash: hash }) =>
      request(article(id, item) + '/approve', { contentHash: hash }),
  );
}

function registerPublishing(server: ToolRegistry, request: Request) {
  const content = (id: string) => '/projects/' + id + '/content';
  const article = (id: string, item: string) => content(id) + '/articles/' + item;
  server.registerTool(
    'publish_content_article',
    {
      description:
        'Publish an approved article, passing the content hash of the version that was read. Sites then read it through list_published_content and every webhook of the project hears about it. Publishing puts the article on a live site, so ask the person first.',
      inputSchema: { projectId, articleId, contentHash },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id, articleId: item, contentHash: hash }) => request(article(id, item) + '/publish', { contentHash: hash }),
  );
  server.registerTool(
    'unpublish_content_article',
    {
      description:
        'Take a published article off the sites that read it. The article stays in the workspace and can be published again. Ask the person first.',
      inputSchema: { projectId, articleId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id, articleId: item }) => request(article(id, item) + '/unpublish', {}),
  );
  server.registerTool(
    'list_published_content',
    {
      description: 'List the published articles a site shows, newest first, each at its published revision. Each has a kind: news when it was written about a news story, video when it was written from a YouTube video, article otherwise. Pass kind to list only one of them.',
      inputSchema: { projectId, kind: z.enum(['article', 'news', 'video']).optional(), ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, kind, limit, offset }) => request(content(id) + '/published' + query({ kind, limit, offset })),
  );
  server.registerTool(
    'get_published_content',
    {
      description: 'Read a published article by its slug, with its Markdown, the same body as HTML and the structured data a page can embed.',
      inputSchema: { projectId, slug },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, slug: path }) => request(content(id) + '/published/' + path),
  );
}

function registerWebhooks(server: ToolRegistry, request: Request) {
  const webhooks = (id: string) => '/projects/' + id + '/content/webhooks';
  const webhookId = z.uuid();
  server.registerTool(
    'list_content_webhooks',
    {
      description: 'List the webhooks that hear when an article is published or taken down, and whether each is on.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(webhooks(id)),
  );
  server.registerTool(
    'create_content_webhook',
    {
      description:
        'Add an HTTPS address that receives article.published and article.unpublished events. The answer holds the signing secret once: hand it to the person or store it on their site right away. Each request carries Pinler-Signature t=<seconds>,v1=<hex>, the HMAC-SHA256 of the timestamp, a dot and the body.',
      inputSchema: { projectId, url: z.url({ protocol: /^https?$/ }).max(2048) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, url }) => request(webhooks(id), { url }),
  );
  server.registerTool(
    'update_content_webhook',
    {
      description: 'Turn a webhook on or off. While it is off, events are not sent to it.',
      inputSchema: { projectId, webhookId, enabled: z.boolean() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, webhookId: hook, enabled }) => request(webhooks(id) + '/' + hook, { enabled }, undefined, 'PATCH'),
  );
  server.registerTool(
    'remove_content_webhook',
    {
      description: 'Remove a webhook. Events still waiting for it are dropped, and its past deliveries stay readable. Ask the person first.',
      inputSchema: { projectId, webhookId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, webhookId: hook }) => request(webhooks(id) + '/' + hook, undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'list_content_deliveries',
    {
      description: 'List the events sent to a webhook, newest first, with the status the site answered and why an attempt failed.',
      inputSchema: { projectId, webhookId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, webhookId: hook, limit, offset }) =>
      request(webhooks(id) + '/' + hook + '/deliveries' + query({ limit, offset })),
  );
  server.registerTool(
    'retry_content_delivery',
    {
      description: 'Send an event to its webhook again, with a fresh set of attempts. The site sees the same delivery id.',
      inputSchema: { projectId, deliveryId: z.uuid() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true },
    },
    ({ projectId: id, deliveryId }) => request('/projects/' + id + '/content/deliveries/' + deliveryId + '/retry', {}),
  );
}

function registerSite(server: ToolRegistry, request: Request) {
  const site = (id: string) => '/projects/' + id + '/content/site';
  server.registerTool(
    'get_content_site',
    {
      description: 'Read where the project\'s site shows its articles: the article address with {slug} in place of the slug, or null.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(site(id)),
  );
  server.registerTool(
    'update_content_site',
    {
      description:
        'Set the article address, a URL on the project domain with {slug} where each article\'s slug goes, for example https://example.com/blog/{slug}. Published articles then carry their address in the content API, webhook events and structured data. Null clears it. indexNow turns IndexNow on or off; turning it on needs the address and makes the key the site must serve at keyLocation.',
      inputSchema: { projectId, articleAddress: z.string().trim().max(2048).nullable().optional(), indexNow: z.boolean().optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, ...fields }) => request(site(id), fields, undefined, 'PATCH'),
  );
  server.registerTool(
    'check_content_index_key',
    {
      description:
        'Check that the site serves the IndexNow key file at keyLocation, the way a search engine reads it. Search engines ignore the submissions until it does.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true, openWorldHint: true },
    },
    ({ projectId: id }) => request(site(id) + '/key-check', {}),
  );
  const pings = (id: string) => '/projects/' + id + '/content/index-pings';
  server.registerTool(
    'list_content_index_pings',
    {
      description:
        'List the article addresses Pinler sent to search engines through IndexNow, newest first, with what IndexNow answered and why an attempt failed.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) => request(pings(id) + query({ limit, offset })),
  );
  server.registerTool(
    'retry_content_index_ping',
    {
      description: 'Send an address to IndexNow again with a fresh set of attempts, for example once the key file is in place.',
      inputSchema: { projectId, pingId: z.uuid() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true },
    },
    ({ projectId: id, pingId }) => request(pings(id) + '/' + pingId + '/retry', {}),
  );
  server.registerTool(
    'list_content_index_checks',
    {
      description:
        'List whether Google indexed each published article address, newest first, with Search Console\'s verdict and explanation, the last crawl and when the next check runs. Search Console is asked one, three, seven and fourteen days after an article goes live, until Google has indexed it.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) =>
      request('/projects/' + id + '/content/index-checks' + query({ limit, offset })),
  );
  server.registerTool(
    'check_content_article_index',
    {
      description:
        'Ask Search Console now whether Google indexed a published article at its live address, and start its checks if it has none yet. Needs the article address and a Search Console connection.',
      inputSchema: { projectId, articleId },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true },
    },
    ({ projectId: id, articleId: item }) =>
      request('/projects/' + id + '/content/articles/' + item + '/index-check', {}),
  );
}

function registerRepository(server: ToolRegistry, request: Request) {
  const repository = (id: string) => '/projects/' + id + '/content/repository';
  server.registerTool(
    'get_content_repository',
    {
      description: 'Read the GitHub repository that receives the project\'s published articles: owner/name, branch, folder and file type.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(repository(id)),
  );
  server.registerTool(
    'update_content_repository',
    {
      description:
        'Set the GitHub repository that receives published articles. Publishing then opens a pull request that adds or updates folder/slug.extension, and unpublishing opens one that removes it. branch null uses the repository\'s default branch. enabled turns it on or off. Ask the person before changing where articles go.',
      inputSchema: { projectId, repository: z.string().trim().min(3).max(140).optional(),
        branch: z.string().trim().min(1).max(200).nullable().optional(), folder: z.string().max(300).optional(),
        extension: z.enum(['md', 'mdx']).optional(), enabled: z.boolean().optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, ...fields }) => request(repository(id), fields, undefined, 'PATCH'),
  );
  server.registerTool(
    'check_content_repository',
    {
      description: 'Check that the workspace\'s connected GitHub account can find the repository and push to it.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true, openWorldHint: true },
    },
    ({ projectId: id }) => request(repository(id) + '/check', {}),
  );
  const syncs = (id: string) => '/projects/' + id + '/content/repository-syncs';
  server.registerTool(
    'list_content_repository_syncs',
    {
      description:
        'List the pull requests Pinler opened in the repository for published and unpublished articles, newest first, with why a sync failed.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) => request(syncs(id) + query({ limit, offset })),
  );
  server.registerTool(
    'retry_content_repository_sync',
    {
      description: 'Run a repository sync again with a fresh set of attempts, for example once the account can push to the repository.',
      inputSchema: { projectId, syncId: z.uuid() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true },
    },
    ({ projectId: id, syncId }) => request(syncs(id) + '/' + syncId + '/retry', {}),
  );
}

function registerCms(server: ToolRegistry, request: Request) {
  const connections = (id: string) => '/projects/' + id + '/content/cms-connections';
  const connectionId = z.uuid();
  const credentials = { user: z.string().trim().min(1).max(200).optional(), password: z.string().min(1).max(200).optional(),
    key: z.string().trim().min(1).max(200).optional() };
  server.registerTool(
    'list_content_cms_connections',
    {
      description: 'List the WordPress and Ghost sites that receive the project\'s published articles, whether each is on, and whether it publishes posts live or as drafts.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(connections(id)),
  );
  server.registerTool(
    'create_content_cms_connection',
    {
      description:
        'Connect a WordPress or Ghost site. WordPress needs user and an application password made for Pinler; Ghost needs key, the Admin API key of a custom integration. They are sealed and never returned. Publishing an article then creates or updates its post there, and unpublishing turns the post back into a draft. publishAs draft leaves posts for the person to publish on the site. Ask the person before connecting a site.',
      inputSchema: { projectId, kind: z.enum(['wordpress', 'ghost']), siteUrl: z.url({ protocol: /^https?$/ }).max(2048),
        ...credentials, publishAs: z.enum(['publish', 'draft']).optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, ...fields }) => request(connections(id), fields),
  );
  server.registerTool(
    'update_content_cms_connection',
    {
      description:
        'Turn a site connection on or off, switch between live posts and drafts, or replace its credentials. A WordPress password sent alone keeps the saved user name.',
      inputSchema: { projectId, connectionId, enabled: z.boolean().optional(), publishAs: z.enum(['publish', 'draft']).optional(),
        ...credentials },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, connectionId: connection, ...fields }) => request(connections(id) + '/' + connection, fields, undefined, 'PATCH'),
  );
  server.registerTool(
    'remove_content_cms_connection',
    {
      description: 'Remove a site connection. Changes still waiting for it are dropped, and the posts stay on the site. Ask the person first.',
      inputSchema: { projectId, connectionId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, connectionId: connection }) => request(connections(id) + '/' + connection, undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'check_content_cms_connection',
    {
      description: 'Check that the saved credentials can publish posts on the site.',
      inputSchema: { projectId, connectionId },
      annotations: { readOnlyHint: true, openWorldHint: true },
    },
    ({ projectId: id, connectionId: connection }) => request(connections(id) + '/' + connection + '/check', {}),
  );
  server.registerTool(
    'list_content_cms_syncs',
    {
      description: 'List the posts Pinler created or updated on a connected site, newest first, with the post address and why a sync failed.',
      inputSchema: { projectId, connectionId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, connectionId: connection, limit, offset }) =>
      request(connections(id) + '/' + connection + '/syncs' + query({ limit, offset })),
  );
  server.registerTool(
    'retry_content_cms_sync',
    {
      description: 'Run a site sync again with a fresh set of attempts, for example once the credentials are replaced.',
      inputSchema: { projectId, syncId: z.uuid() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true },
    },
    ({ projectId: id, syncId }) => request('/projects/' + id + '/content/cms-syncs/' + syncId + '/retry', {}),
  );
}

function registerLinks(server: ToolRegistry, request: Request) {
  const pages = (id: string) => '/projects/' + id + '/content/link-pages';
  server.registerTool(
    'list_content_link_pages',
    {
      description:
        'List the pages of the project\'s site that articles can link to, most clicked first: pages read from its sitemaps or Search Console, and pages added by hand. Published articles are linked to as well without being listed. A page with excluded true is never suggested.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) => request(pages(id) + query({ limit, offset })),
  );
  server.registerTool(
    'list_content_link_refreshes',
    {
      description:
        'List the reads of the sitemaps and Search Console for pages to link to, newest first: whether someone asked or the schedule ran it, the pages found, added, marked gone from the sitemaps and brought back, and what limited the reading.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) =>
      request('/projects/' + id + '/content/link-refreshes' + query({ limit, offset })),
  );
  server.registerTool(
    'list_content_updates',
    {
      description:
        'List the published articles worth updating. newerPages: articles that could link to pages found after they went out or to articles published since, up to three pages each, oldest article first. losingClicks: articles that had at least 20 clicks in the four weeks before the last 28 days and kept at most 70% of them, from the last refresh with Search Console connected. Update an article through update_content_article; it goes through approval again.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request('/projects/' + id + '/content/updates'),
  );
  server.registerTool(
    'add_content_link_page',
    {
      description: 'Add a public page of the project domain that articles can link to, with an optional name.',
      inputSchema: { projectId, url: z.string().trim().min(1).max(2048), title: z.string().trim().min(1).max(300).optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, ...fields }) => request(pages(id), fields),
  );
  server.registerTool(
    'update_content_link_page',
    {
      description: 'Leave a page out of the links with excluded true, bring it back with false, or name it. A null title clears the name.',
      inputSchema: { projectId, pageId: z.uuid(), excluded: z.boolean().optional(),
        title: z.string().trim().min(1).max(300).nullable().optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, pageId, ...fields }) => request(pages(id) + '/' + pageId, fields, undefined, 'PATCH'),
  );
  server.registerTool(
    'refresh_content_link_pages',
    {
      description:
        'Read the site\'s sitemaps, up to 100 pages, and, when Search Console is connected, its 500 most clicked pages of the last four weeks. New pages are added; listed pages keep their name and whether they are left out. A page first found in the sitemaps that a complete read no longer lists is marked missingSince and no longer suggested, and the mark goes when it is listed again. With Search Console it also reads the clicks of each published article over the last 28 days and the 28 before. Returns what was found, added, marked and brought back, how many articles were read, and what limited the reading.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id }) => request(pages(id) + '/refresh', {}),
  );
  server.registerTool(
    'get_content_link_suggestions',
    {
      description:
        'Suggest up to five pages of the site an article could link to: the ones sharing the most words with its query, title and section headings. Pages it already links to and pages left out are skipped.',
      inputSchema: { projectId, articleId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, articleId: item }) => request('/projects/' + id + '/content/articles/' + item + '/link-suggestions'),
  );
}

function registerCovers(server: ToolRegistry, request: Request) {
  const article = (id: string, item: string) => '/projects/' + id + '/content/articles/' + item;
  server.registerTool(
    'search_cover_images',
    {
      description:
        'Find up to 24 openly licensed photos on Wikimedia Commons for an article\'s cover, each with its licence and the credit to show. Without words, the search uses the article\'s query, then its title. Show the person a few and let them choose.',
      inputSchema: { projectId, articleId, words: z.string().trim().min(1).max(200).optional() },
      annotations: { readOnlyHint: true, openWorldHint: true },
    },
    ({ projectId: id, articleId: item, words }) => request(article(id, item) + '/cover-options' + query({ q: words })),
  );
  server.registerTool(
    'set_article_cover',
    {
      description:
        'Set the photo the person chose as the cover of an article. Give the revision you read, the photo\'s page from search_cover_images and an alt text that says what the photo shows. The licence and credit are read again from the source. A new cover is a new version, so the person approves the article again.',
      inputSchema: {
        projectId,
        articleId,
        revision: z.number().int().min(1),
        page: z.url({ protocol: /^https$/ }).max(2048),
        alt: z.string().trim().min(1).max(300),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id, articleId: item, ...cover }) =>
      request(article(id, item) + '/cover', { ...cover, origin: 'agent' }, undefined, 'PUT'),
  );
  server.registerTool(
    'set_article_tool',
    {
      description:
        'Set a mini-tool on an article: a small calculator, generator or checker the published page shows after the opening paragraph. Write only what goes inside <body>, with the styles and script inline. It runs in a sandboxed frame with no network, no outside files, no forms, no dialogs and no browser storage, so it works only with what the visitor enters. Give the revision you read. The answer has the checks; a new tool is a new version, so the person approves the article again.',
      inputSchema: {
        projectId,
        articleId,
        revision: z.number().int().min(1),
        title: z.string().trim().min(1).max(120).describe('The name screen readers read out, such as No-show cost calculator.'),
        html: z.string().min(1).max(100000),
        height: z.number().int().min(120).max(2000).optional().describe('The frame height in pixels. Defaults to 480.'),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, articleId: item, ...tool }) =>
      request(article(id, item) + '/tool', { ...tool, origin: 'agent' }, undefined, 'PUT'),
  );
  server.registerTool(
    'write_article_tool',
    {
      description:
        'Ask Pinler to write the mini-tool of an article from a one-line description, with a writing model the workspace connected (list_content_writers). It spends tokens on the workspace\'s model account, so ask the person first. It runs in the background: read the article with get_content_article until toolWriting is done or failed. The tool passes the same checks as set_article_tool: one with a check marked to fix is not saved and the failure lists those checks, and a saved tool is a new version, so the person approves the article again.',
      inputSchema: {
        projectId,
        articleId,
        writerId: z.string().regex(/^[a-z][a-z0-9-]{1,63}$/),
        description: z.string().trim().min(1).max(300).describe('What the tool should do, such as a tip calculator for salon bookings.'),
        height: z.number().int().min(120).max(2000).optional().describe('The frame height in pixels. Without it the model chooses one.'),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true },
    },
    ({ projectId: id, articleId: item, ...input }) => request(article(id, item) + '/tool/write', input),
  );
  server.registerTool(
    'remove_article_tool',
    {
      description:
        'Remove the mini-tool of an article. Give the revision you read. Removing it is a new version, so the person approves the article again.',
      inputSchema: { projectId, articleId, revision: z.number().int().min(1) },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, articleId: item, revision }) =>
      request(article(id, item) + '/tool' + query({ revision }), undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'remove_article_cover',
    {
      description:
        'Remove the cover of an article. Give the revision you read. Removing it is a new version, so the person approves the article again.',
      inputSchema: { projectId, articleId, revision: z.number().int().min(1) },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, articleId: item, revision }) =>
      request(article(id, item) + '/cover' + query({ revision }), undefined, undefined, 'DELETE'),
  );
}

function registerVideos(server: ToolRegistry, request: Request) {
  const content = (id: string) => '/projects/' + id + '/content';
  server.registerTool(
    'list_video_options',
    {
      description:
        'List the YouTube videos a finished video search found, with channel, length and views. Start the search with run_research, the videos capability of a provider that has it and a query, then follow it with get_run until it completes. A video whose excludedCompetitor is set comes from or names a competitor the person excluded: never offer it. To add a video, put its address alone on a line of the article with update_content_article.',
      inputSchema: { projectId, runId: z.uuid() },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, runId }) => request(content(id) + '/video-options' + query({ run: runId })),
  );
  server.registerTool(
    'read_video',
    {
      description:
        'Read the title and channel of a YouTube video address the person gave, before putting it in an article. It uses no research allowance. A private, removed or unembeddable video is refused. Do not add a video whose excludedCompetitor is set.',
      inputSchema: { projectId, url: z.url({ protocol: /^https?$/ }).max(2000) },
      annotations: { readOnlyHint: true, openWorldHint: true },
    },
    ({ projectId: id, url }) => request(content(id) + '/video-lookup' + query({ url })),
  );
}

function registerExport(server: ToolRegistry, request: Request) {
  server.registerTool(
    'export_content',
    {
      description:
        'Export everything the project holds about its content as one JSON document: the content settings, every headline with its keyword evidence, every article with all its saved versions, everything sent to sites, repositories and IndexNow, index checks and search performance. Use it when the person wants to keep, move or audit their content. It can be several megabytes for a large project: for one article, use get_content_article instead.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request('/projects/' + id + '/content/export'),
  );
}
