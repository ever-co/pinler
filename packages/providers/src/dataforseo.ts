import { z } from 'zod';
import { commercialResearch } from './commercial-research.js';
import { marketCalls, marketOperations, marketRequest, marketResult } from './market-mentions.js';
import { analyzeAnswer, unreportedAnswerLocale } from './answers.js';
import { comparisonField, joinAnnotatedAnswer } from './citations.js';
import {
  credential,
  projectHost,
  type AccountContext,
  textField,
  type Context,
  type Input,
  type Operation,
  type ResearchPlugin,
  type Result,
} from './contracts.js';
import { jsonRequest, num, obj, ranks, rows, safeLink, str, type Row } from './vendor-utils.js';

const keyword = textField('keyword', 'Seed keyword', true);
const location = {
  name: 'locationCode',
  label: 'Provider location code (optional)',
  type: 'number' as const,
};
const device = { name: 'device', label: 'Device', type: 'select' as const, options: ['desktop', 'mobile'] };
const target = textField('target', 'Target domain (defaults to this project)');
const competingSite = textField('competitor', 'Competing domain', true);
const engines = ['chat_gpt', 'claude', 'gemini', 'perplexity'];
const operations: Record<string, Operation> = {
  ...marketOperations,
  keywords: {
    metered: true,
    description: 'Research related keywords and their volume, CPC and difficulty.',
    fields: [keyword, location],
  },
  rank: {
    metered: true,
    description: 'Check project position and competing organic results.',
    fields: [keyword, location, device],
  },
  backlinks: {
    metered: true,
    description: 'Inspect referring domains and link totals for a domain.',
    fields: [target],
  },
  links: {
    metered: true,
    description: 'Inspect individual inbound links and their anchors.',
    fields: [target],
  },
  domain: {
    metered: true,
    description: 'Read a domain’s organic search footprint.',
    fields: [target, location],
  },
  competitors: {
    metered: true,
    description: 'Find domains competing in organic search.',
    fields: [target, location],
  },
  'keyword-gap': {
    metered: true,
    description:
      'Find organic queries where a competing site appears and the project domain is absent from the supplier index.',
    fields: [competingSite, location],
  },
  'link-gap': {
    metered: true,
    description:
      'Find referring domains linking to a competitor but absent from the project backlink profile.',
    fields: [competingSite],
  },
  answers: {
    metered: true,
    description: 'Collect a web-grounded model API response and available citations.',
    fields: [
      textField('prompt', 'Buyer question', true),
      { name: 'engine', label: 'Model provider', type: 'select', options: engines, required: true },
      textField('model', 'Provider model identifier', true),
      textField('brand', 'Brand name to match'),
      comparisonField,
    ],
  },
};
function geo(input: Input, ctx: Pick<Context, 'market' | 'language'>) {
  if (input.locationCode !== undefined)
    return {
      location_code: z.coerce.number().int().positive().parse(input.locationCode),
      language_code: ctx.language,
    };
  const market = ctx.market.trim();
  const region = /^[a-z]{2}$/i.test(market)
    ? new Intl.DisplayNames(['en'], { type: 'region' }).of(market.toUpperCase())
    : market;
  if (!region) throw new Error('A market or supplier location code is required.');
  return { location_name: region, language_code: ctx.language };
}
// One live task per request. A commercial lookup with no data (40102) is an empty result.
function supplierTask(raw: Row, emptyAllowed: boolean): Row {
  const tasks = rows(raw.tasks);
  const task = tasks[0];
  if (!Array.isArray(raw.tasks) || raw.tasks.length !== 1 || tasks.length !== 1 || !task)
    throw new Error('The data supplier returned an invalid task envelope.');
  if (raw.status_code !== 20000 || (task.status_code !== 20000 && !(emptyAllowed && task.status_code === 40102)))
    throw new Error(
      'Data supplier did not complete this task (status ' +
        String(raw.status_code === 20000 ? task.status_code : raw.status_code) +
        ').',
    );
  return task;
}
export const dataforseo: ResearchPlugin = {
  id: 'dataforseo',
  version: 1,
  name: 'DataForSEO',
  operations,
  planMeteredCalls(capability, input, project) {
    if (project && (capability === 'market-sources' || capability === 'market-history')) {
      marketRequest(capability, input, geo(input, project), projectHost(project));
      return 1;
    }
    return marketCalls(capability, input);
  },
  credentialFields: [
    { name: 'login', label: 'API login', secret: false, required: true },
    { name: 'password', label: 'API password', secret: true, required: true },
  ],
  configured: (ctx) =>
    Boolean(
      credential(ctx, 'login', 'DATAFORSEO_LOGIN') && credential(ctx, 'password', 'DATAFORSEO_PASSWORD'),
    ),
  async run(cap, input, ctx) {
    const query = () => z.string().trim().min(1).max(700).parse(input.keyword);
    const supplierDomain = (value: unknown) => z.hostname().parse(value).toLowerCase().replace(/^www\./, '');
    const project = () => supplierDomain(projectHost(ctx));
    const domain = () => supplierDomain(input.target ?? project());
    const competitor = () => {
      const other = supplierDomain(input.competitor);
      if (other === project()) throw new Error('Choose a different competing domain.');
      return other;
    };
    let path: string, body: Input;
    const marketIndex = cap === 'market-sources' || cap === 'market-history';
    switch (cap) {
      case 'market-sources':
      case 'market-history':
        ({ path, body } = marketRequest(cap, input, geo(input, ctx), project()));
        break;
      case 'keywords':
        path = 'dataforseo_labs/google/keyword_ideas/live';
        body = { keywords: [query()], ...geo(input, ctx), limit: 50 };
        break;
      case 'rank':
        path = 'serp/google/organic/live/advanced';
        body = {
          keyword: query(),
          ...geo(input, ctx),
          device: z.enum(['desktop', 'mobile']).default('desktop').parse(input.device),
          depth: 20,
        };
        break;
      case 'domain':
        path = 'dataforseo_labs/google/domain_rank_overview/live';
        body = { target: domain(), ...geo(input, ctx) };
        break;
      case 'competitors':
        path = 'dataforseo_labs/google/competitors_domain/live';
        body = { target: domain(), ...geo(input, ctx), item_types: ['organic'], limit: 30 };
        break;
      case 'backlinks':
        path = 'backlinks/summary/live';
        body = { target: domain(), include_subdomains: true, backlinks_status_type: 'live' };
        break;
      case 'links':
        path = 'backlinks/backlinks/live';
        body = { target: domain(), include_subdomains: true, backlinks_status_type: 'live', mode: 'as_is', limit: 50 };
        break;
      case 'keyword-gap':
        path = 'dataforseo_labs/google/domain_intersection/live';
        body = {
          target1: competitor(),
          target2: project(),
          intersections: false,
          item_types: ['organic'],
          ...geo(input, ctx),
          order_by: ['keyword_data.keyword_info.search_volume,desc'],
          limit: 50,
        };
        break;
      case 'link-gap':
        path = 'backlinks/domain_intersection/live';
        body = { targets: { '1': competitor() }, exclude_targets: [project()], include_subdomains: true,
          backlinks_status_type: 'live', limit: 50 };
        break;
      case 'answers': {
        const engine = z.enum(['chat_gpt', 'claude', 'gemini', 'perplexity']).parse(input.engine);
        path = 'ai_optimization/' + engine + '/llm_responses/live';
        body = {
          user_prompt: z.string().trim().min(1).max(4000).parse(input.prompt),
          model_name: z.string().min(1).max(150).parse(input.model),
        };
        if (engine !== 'perplexity') body.web_search = true;
        break;
      }
      default:
        throw new Error('Unsupported research operation.');
    }
    const auth = Buffer.from(
      credential(ctx, 'login', 'DATAFORSEO_LOGIN') + ':' + credential(ctx, 'password', 'DATAFORSEO_PASSWORD'),
    ).toString('base64');
    const raw = await jsonRequest(
      'https://api.dataforseo.com/v3/' + path,
      {
        method: 'POST',
        headers: { authorization: 'Basic ' + auth, 'content-type': 'application/json' },
        body: JSON.stringify([body]),
      },
      'Data supplier',
      marketIndex ? 125_000 : undefined,
    );
    const commercial = cap !== 'rank' && cap !== 'answers';
    const task = supplierTask(raw, commercial);
    const data = rows(task.result)[0],
      items = rows(data?.items);
    const meta = {
      taskId: task.id,
      datetime: data?.datetime,
      location: data?.location_code,
      language: ctx.language,
      device: body.device,
    };
    let result: Result = { observations: [], recommendations: [] };
    if (cap === 'rank') {
      result = ranks(
        ctx,
        query(),
        items
          .filter((x) => x.type === 'organic' && safeLink(x.url))
          .map((x) => ({
            kind: 'organic-result',
            label: str(x.title) || str(x.domain),
            value: num(x.rank_group),
            url: safeLink(x.url),
            details: { ...meta, absolutePosition: x.rank_absolute },
          })),
        { ...meta, requestedDepth: body.depth },
        Array.isArray(data?.items) ? data.items.filter(item => {
          // An unclassified entry might have been organic; include it when assessing coverage.
          const type = obj(item).type;
          return typeof type !== 'string' || !type.trim() || type === 'organic';
        }).length : null,
      );
    } else if (cap === 'answers') {
      const sections = items.flatMap((x) => rows(x.sections));
      const sample = joinAnnotatedAnswer(
        sections.map((s) => ({ text: str(s.text), annotations: s.annotations })),
        '\n\n',
        'data',
      );
      if (!sample.answer.trim()) throw new Error('The engine returned no readable answer.');
      const timestamp = str(data?.datetime).trim()
        .replace(/^(\d{4}-\d\d-\d\d) (\d\d:\d\d:\d\d(?:\.\d+)?) ([+-]\d\d:\d\d)$/, '$1T$2$3');
      const observed = z.iso.datetime({ offset: true }).safeParse(timestamp);
      result = analyzeAnswer(ctx, {
        prompt: str(body.user_prompt),
        localization: unreportedAnswerLocale(ctx),
        model: str(data?.model_name).trim() || undefined,
        requestedModel: str(body.model_name),
        engine: str(input.engine),
        method: 'model-api',
        observedAt: observed.success ? observed.data : undefined,
        supplierSearchId: str(task.id).trim() || undefined,
        brand: str(input.brand),
        ...sample,
        comparisonDomains: input.comparisonDomains,
      });
    } else if (marketIndex) {
      result = marketResult(cap, input, body, task);
    } else {
      result = commercialResearch(cap, body, task);
    }
    const cost = num(task.cost);
    if (cost !== null && cost >= 0) result.cost = { amount: cost, currency: 'USD' };
    return result;
  },
};

export const keywordOverviewLimit = 10;

export function keywordDataConfigured(): boolean {
  return dataforseo.configured({});
}

function supplierAuthorization(ctx: AccountContext): string {
  const pair = credential(ctx, 'login', 'DATAFORSEO_LOGIN') + ':' + credential(ctx, 'password', 'DATAFORSEO_PASSWORD');
  return 'Basic ' + Buffer.from(pair).toString('base64');
}

function overviewRow(keyword: string, items: Row[]) {
  const item = items.find((row) => str(row.keyword).toLowerCase() === keyword.toLowerCase());
  const info = obj(item?.keyword_info);
  const properties = obj(item?.keyword_properties);
  return {
    keyword,
    difficulty: num(properties.keyword_difficulty),
    searchVolume: num(info.search_volume),
    competition: num(info.competition),
    competitionLevel: str(info.competition_level) || null,
    cpc: num(info.cpc),
  };
}

// Difficulty, volume and competition for a short keyword list, with the operator's own supplier account.
export async function keywordOverview(keywords: string[], market: Pick<Context, 'market' | 'language'>) {
  const list = z.array(z.string().trim().min(1).max(80)).min(1).max(keywordOverviewLimit).parse(keywords);
  const body = { keywords: list, ...geo({}, market) };
  const raw = await jsonRequest(
    'https://api.dataforseo.com/v3/dataforseo_labs/google/keyword_overview/live',
    {
      method: 'POST',
      headers: { authorization: supplierAuthorization({}), 'content-type': 'application/json' },
      body: JSON.stringify([body]),
    },
    'Data supplier',
    30_000,
  );
  const task = supplierTask(raw, true);
  const items = rows(rows(task.result)[0]?.items);
  return { keywords: list.map((keyword) => overviewRow(keyword, items)), cost: num(task.cost) };
}
