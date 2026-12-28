import { setTimeout as wait } from 'node:timers/promises';
import { z } from 'zod';
import { autocompleteOperation, collectAutocomplete } from './autocomplete.js';
import { analyzeAnswer } from './answers.js';
import { searchSurfaceEvidence } from './search-surface-evidence.js';
import { collectVideos, videoSearchOperation } from './video-search.js';
import { collectNews, newsSearchOperation } from './news-search.js';
import { collectTranscript, videoTranscriptOperation } from './video-transcript.js';
import { comparisonField } from './citations.js';
import { credential, textField, type ResearchPlugin, type Result } from './contracts.js';
import { num, obj, ranks, receiptTime, record, rows, safeLink, str, type Row } from './vendor-utils.js';

const country = textField('country', 'Country code (if different from project)');
const freshness = z.enum(['allow cached results', 'request fresh results']);
const answerSurface = z.enum(['google_ai_mode', 'google_ai_overview']);
const searchText = z.string().trim().min(1).max(700);
const answerInput = z.object({ engine: answerSurface, prompt: searchText });
const answerCallLimit = (engine: string) => engine === 'google_ai_overview' ? 2 : 1;

// A fresh search cannot use async mode. Allow time for the supplier to collect the results.
const searchTimeoutMs = 5 * 60_000;
const searchIdPattern = /^[a-f\d]{24}$/i;
const pending = (data: Row) => ['Queued', 'Processing'].includes(str(obj(data.search_metadata).status));

async function collectSearch(args: Record<string, string>): Promise<{ data: Row; archiveReads: number }> {
  const signal = AbortSignal.timeout(searchTimeoutMs);
  const search = new URL('https://serpapi.com/search.json');
  search.search = new URLSearchParams(args).toString();
  const initial = await fetch(search, { redirect: 'error', signal });
  const headerId = initial.headers.get('serpapi-search-id') ?? '';
  if (!initial.ok) {
    await initial.body?.cancel();
    if (!searchIdPattern.test(headerId) || initial.status < 500)
      throw new Error('Search supplier returned HTTP ' + initial.status + '.');
  }
  let result: Row | undefined;
  if (initial.ok) {
    try {
      result = record.parse(await initial.json());
    } catch {
      if (!searchIdPattern.test(headerId)) throw new Error('Search supplier returned an unreadable response.');
    }
    if (result && searchIdPattern.test(headerId)) {
      const metadata = obj(result.search_metadata);
      if (metadata.id && metadata.id !== headerId) throw new Error('Search supplier returned conflicting receipts.');
      result.search_metadata = { ...metadata, id: headerId };
    }
  }
  if (result && !pending(result)) return { data: result, archiveReads: 0 };
  const id = str(obj(result?.search_metadata).id) || headerId;
  if (!searchIdPattern.test(id)) throw new Error('The pending search returned no valid archive receipt.');
  const archive = new URL('https://serpapi.com/searches/' + id + '.json');
  archive.searchParams.set('api_key', args.api_key);
  const archiveSignal = AbortSignal.timeout(60_000);
  let archiveReads = 0;
  // Only retrieve this submitted search. Submitting again could consume another credit.
  for (;;) {
    const response = await fetch(archive, { redirect: 'error', signal: archiveSignal });
    archiveReads++;
    if (!response.ok) {
      await response.body?.cancel();
      throw new Error('Search archive returned HTTP ' + response.status + '.');
    }
    const archived = record.parse(await response.json());
    if (str(obj(archived.search_metadata).id) !== id)
      throw new Error('Search archive returned a different receipt.');
    if (!pending(archived)) return { data: archived, archiveReads };
    await wait(2_000, undefined, { signal: archiveSignal });
  }
}

export const serpapi: ResearchPlugin = {
  id: 'serpapi',
  version: 1,
  name: 'SerpApi',
  credentialFields: [{ name: 'apiKey', label: 'API key', secret: true, required: true }],
  configured: (ctx) => Boolean(credential(ctx, 'apiKey', 'SERPAPI_KEY')),
  operations: {
    rank: {
      metered: true,
      description: 'Collect a localized organic results page.',
      fields: [
        textField('keyword', 'Keyword', true),
        { name: 'device', label: 'Device', type: 'select', options: ['desktop', 'mobile'] },
        { name: 'freshness', label: 'Result freshness', type: 'select', options: freshness.options },
        country,
      ],
    },
    answers: {
      metered: true,
      metering: 'per-call',
      description: 'Observe a Google AI answer. AI Mode submits one search. AI Overview can submit a second search to retrieve the answer.',
      fields: [
        textField('prompt', 'Buyer question', true),
        {
          name: 'engine',
          label: 'Answer surface',
          type: 'select',
          options: answerSurface.options,
          required: true,
        },
        textField('brand', 'Brand name to match'),
        comparisonField,
        country,
      ],
    },
    keywords: autocompleteOperation,
    videos: videoSearchOperation,
    news: newsSearchOperation,
    transcript: videoTranscriptOperation,
  },
  planMeteredCalls(capability, input) {
    return capability === 'answers' ? answerCallLimit(answerInput.parse(input).engine) : 1;
  },
  async run(cap, input, ctx) {
    if (cap === 'keywords') return collectAutocomplete(input, ctx, params =>
      collectSearch({ ...params, api_key: credential(ctx, 'apiKey', 'SERPAPI_KEY')! }));
    if (cap === 'videos') return collectVideos(input, ctx, params =>
      collectSearch({ ...params, api_key: credential(ctx, 'apiKey', 'SERPAPI_KEY')! }));
    if (cap === 'transcript') return collectTranscript(input, ctx, params =>
      collectSearch({ ...params, api_key: credential(ctx, 'apiKey', 'SERPAPI_KEY')! }));
    if (cap === 'news') return collectNews(input, ctx, params =>
      collectSearch({ ...params, api_key: credential(ctx, 'apiKey', 'SERPAPI_KEY')! }));
    const selection = cap === 'answers' ? answerInput.parse(input) : undefined;
    const query = selection?.prompt ?? searchText.parse(input.keyword);
    const engine = selection?.engine ?? 'google';
    const params: Record<string, string> = {
      engine: engine === 'google_ai_overview' ? 'google' : engine,
      q: query,
      hl: ctx.language,
      api_key: credential(ctx, 'apiKey', 'SERPAPI_KEY')!,
    };
    const region = input.country || (/^[a-z]{2}$/i.test(ctx.market) ? ctx.market : undefined);
    if (region)
      params.gl = z
        .string()
        .regex(/^[a-z]{2}$/i)
        .parse(region)
        .toLowerCase();
    else params.location = ctx.market;
    if (!selection) {
      params.device = z.enum(['desktop', 'mobile']).default('desktop').parse(input.device);
      if (freshness.optional().parse(input.freshness) === 'request fresh results') params.no_cache = 'true';
    }
    const market = input.country ? params.gl.toUpperCase() : ctx.market;
    const receipts: { searchId?: string; observedAt?: string; archiveReads: number }[] = [];
    const request = async (args: Record<string, string>) => {
      const { data, archiveReads } = await collectSearch(args);
      if (data.error || obj(data.search_metadata).status === 'Error')
        throw new Error(
          'The search supplier could not complete the query. Check account quota and market availability.',
        );
      const metadata = obj(data.search_metadata);
      receipts.push({ searchId: str(metadata.id) || undefined, observedAt: receiptTime(metadata), archiveReads });
      return data;
    };
    const data = await request(params);
    if (!selection)
      return ranks(
        ctx,
        query,
        rows(data.organic_results)
          .filter((r) => safeLink(r.link))
          .map((r) => ({
            kind: 'organic-result',
            label: str(r.title),
            value: num(r.position),
            url: safeLink(r.link),
            details: { snippet: r.snippet },
          })),
        {
          market,
          country: params.gl,
          language: ctx.language,
          device: params.device,
          supplierSearchId: receipts[0].searchId,
          observedAt: receipts[0].observedAt,
          supplierRequests: 1 + receipts[0].archiveReads,
          searchSubmissions: 1,
          archiveReads: receipts[0].archiveReads,
          freshness: params.no_cache ? 'requested fresh' : 'cache permitted',
        },
        Array.isArray(data.organic_results) ? data.organic_results.length : null,
      );
    let answer = engine === 'google_ai_overview' ? obj(data.ai_overview) : data;
    const pageToken = str(answer.page_token).trim();
    const hasInlineBlocks = Array.isArray(answer.text_blocks) && answer.text_blocks.length > 0;
    if (engine === 'google_ai_overview' && pageToken && !hasInlineBlocks && !str(answer.reconstructed_markdown).trim()) {
      answer = obj(
        (
          await request({
            engine: 'google_ai_overview',
            page_token: pageToken,
            api_key: credential(ctx, 'apiKey', 'SERPAPI_KEY')!,
          })
        ).ai_overview,
      );
    }
    const evidence = searchSurfaceEvidence('serpapi', answer.text_blocks, answer.references,
      engine === 'google_ai_overview' ? '/ai_overview/text_blocks' : '/text_blocks');
    const markdown = str(answer.reconstructed_markdown);
    const body = markdown.trim() ? markdown : evidence.text;
    const observedAt = receipts.at(-1)?.observedAt ?? receipts[0].observedAt;
    const supplierSearchId = receipts.at(-1)?.searchId;
    function withReceipt(result: Result): Result {
      const archiveReads = receipts.reduce((sum, item) => sum + item.archiveReads, 0);
      result.observations.push({
        kind: 'collection-receipt', label: 'Supplier requests', value: receipts.length + archiveReads,
        details: { engine, market, language: ctx.language, receipts, plannedCalls: answerCallLimit(engine),
          attemptedCalls: receipts.length, searchSubmissions: receipts.length, archiveReads },
      });
      return result;
    }
    if (!body.trim() && Array.isArray(answer.text_blocks) && answer.text_blocks.length)
      throw new Error('The answer surface returned blocks without readable answer text.');
    if (!body.trim() && engine === 'google_ai_overview' && answer.page_token)
      throw new Error('The supplier returned an unresolved Overview continuation.');
    if (!body.trim())
      return withReceipt({
        observations: [
          {
            kind: 'answer-availability',
            label: query,
            value: null,
            details: {
              engine, method: 'search-surface', status: 'no answer returned',
              prompt: query, market, language: ctx.language, observedAt, supplierSearchId,
            },
          },
        ],
        recommendations: [],
      });
    return withReceipt(analyzeAnswer({ ...ctx, market }, {
      prompt: query,
      engine,
      method: 'search-surface',
      answer: body,
      observedAt, supplierSearchId,
      brand: str(input.brand),
      comparisonDomains: input.comparisonDomains,
      citations: evidence.citations, sourcePassages: evidence.sourcePassages, incomplete: evidence.incomplete,
    }));
  },
};
