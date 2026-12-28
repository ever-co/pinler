import { z } from 'zod';
import { autocompleteOperation, collectAutocomplete } from './autocomplete.js';
import { analyzeAnswer } from './answers.js';
import { searchSurfaceEvidence } from './search-surface-evidence.js';
import { resolveGoogleResults } from './searchapi-resolve.js';
import { answerEngines, selectedAnswerEngine, countryCode, consumerLocale, setConsumerParams, chatgptMarkers } from './searchapi-consumers.js';
import { comparisonField } from './citations.js';
import { localGridOperation, planGrid, runLocalGrid } from './local-grid.js';
import { credential, textField, type ResearchPlugin, type Result } from './contracts.js';
import { jsonRequest, num, obj, ranks, rows, safeLink, str } from './vendor-utils.js';

const device = z.enum(['desktop', 'mobile', 'tablet']);

export const searchapi: ResearchPlugin = {
  id: 'searchapi',
  version: 1,
  name: 'SearchApi',
  credentialFields: [{ name: 'apiKey', label: 'API key', secret: true, required: true }],
  configured: (ctx) => Boolean(credential(ctx, 'apiKey', 'SEARCHAPI_API_KEY')),
  operations: {
    rank: {
      metered: true,
      description: 'Measure the project domain’s position on one organic results page.',
      fields: [
        textField('keyword', 'Keyword', true),
        { name: 'device', label: 'Device', type: 'select', options: device.options },
      ],
    },
    answers: {
      metered: true,
      metering: 'per-call',
      description: 'Observe one answer and its cited pages. Supplier credit usage depends on the engine. Ask consumer surfaces in the intended language.',
      fields: [
        textField('prompt', 'Buyer question', true),
        { name: 'engine', label: 'Answer surface (defaults to Google AI Mode)', type: 'select', options: answerEngines.options },
        textField('country', 'Two-letter country override'),
        textField('brand', 'Brand name to match'),
        comparisonField,
      ],
    },
    'local-grid': localGridOperation,
    keywords: autocompleteOperation,
  },
  planMeteredCalls(capability, input) {
    if (capability === 'answers') selectedAnswerEngine(input.engine);
    return capability === 'local-grid' ? planGrid(input).width ** 2 : 1;
  },
  async run(capability, input, ctx) {
    const authorization = 'Bearer ' + credential(ctx, 'apiKey', 'SEARCHAPI_API_KEY');
    const request = (url: URL) => jsonRequest(url,
      { headers: { Authorization: authorization } }, 'SearchApi');
    if (capability === 'keywords') return collectAutocomplete(input, ctx, async params => {
      const url = new URL('https://www.searchapi.io/api/v1/search');
      url.search = new URLSearchParams(params).toString();
      return { data: await request(url), archiveReads: 0 };
    });
    if (capability === 'local-grid') return runLocalGrid(input, ctx, request);
    const isRank = capability === 'rank';
    const engine = isRank ? 'google' : selectedAnswerEngine(input.engine);
    const consumer = engine !== 'google' && engine !== 'google_ai_mode';
    const query = z.string().trim().min(1).max(700).parse(isRank ? input.keyword : input.prompt);
    const url = new URL('https://www.searchapi.io/api/v1/search');
    url.searchParams.set('engine', engine);
    url.searchParams.set('q', query);
    const country = !isRank && input.country != null && input.country !== '' ? countryCode.parse(input.country) : undefined;
    if (!consumer) {
      const market = country ?? ctx.market;
      url.searchParams.set('hl', ctx.language);
      if (/^[a-z]{2}$/i.test(market)) url.searchParams.set('gl', market.toLowerCase());
      else url.searchParams.set('location', market);
    } else setConsumerParams(url.searchParams, engine, ctx, country);
    if (isRank) url.searchParams.set('device', device.default('desktop').parse(input.device));
    const data = await request(url);
    const metadata = obj(data.search_metadata);
    const status = str(metadata.status).toLowerCase();
    if (status !== 'success' || ((isRank || consumer) && data.error)) {
      throw new Error('SearchApi could not complete the request. Check the connection and quota.');
    }
    const captured = z.iso.datetime({ offset: true }).safeParse(metadata.created_at);
    const observedAt = captured.success ? captured.data : undefined;
    const supplierSearchId = str(metadata.id).trim() || undefined;
    const supplied = isRank ? data.organic_results : data.reference_links;
    const { items, receipt } = consumer ? { items: supplied } : await resolveGoogleResults(supplied, authorization);
    const supplierRequests = 1 + (receipt?.freeLookupRequests ?? 0);
    if (isRank) {
      const organic = rows(items).flatMap((row) => {
        const link = safeLink(row.link);
        if (!link) return [];
        return [{
          kind: 'organic-result',
          label: str(row.title),
          value: num(row.position),
          url: link,
          details: { snippet: str(row.snippet) },
        }];
      });
      return ranks(ctx, query, organic, {
        market: ctx.market,
        language: ctx.language,
        device: url.searchParams.get('device'),
        supplierSearchId, observedAt, supplierRequests, searchSubmissions: 1,
        ...(receipt ? { linkResolution: receipt } : {}),
      }, Array.isArray(data.organic_results) ? data.organic_results.length : null);
    }
    const evidence = searchSurfaceEvidence('searchapi', data.text_blocks, items);
    const response = obj(data.response_metadata);
    const model = consumer ? str(response.model).trim() || undefined : undefined;
    const localization = consumer ? consumerLocale(engine, url.searchParams, data, ctx) : undefined;
    const context = !consumer && country ? { ...ctx, market: country.toUpperCase() } : ctx;
    const markdown = consumer ? str(data.markdown) : str(data.markdown).trim();
    const answer = markdown.trim() ? markdown : evidence.text;
    const truncated = engine === 'chatgpt' && response.is_truncated === true;
    const markers = engine === 'chatgpt'
      ? chatgptMarkers(data.citations, markdown, evidence.citations, evidence.sourceOrdinals)
      : undefined;
    let result: Result;
    if (!answer.trim()) {
      if (Array.isArray(data.text_blocks) && data.text_blocks.length)
        throw new Error('The answer surface returned blocks without readable answer text.');
      result = {
        observations: [{
          kind: 'answer-availability',
          label: query,
          value: null,
          details: {
            prompt: query, engine, method: 'search-surface', ...(localization ?? { market: context.market, language: context.language }),
            ...(model ? { model, modelSource: 'provider' } : {}), status: 'no answer returned', supplierSearchId, observedAt,
          },
        }],
        recommendations: [],
      };
    } else result = analyzeAnswer(context, {
      prompt: query, engine, method: 'search-surface', answer, supplierSearchId, observedAt, model, localization,
      citations: evidence.citations, sourcePassages: evidence.sourcePassages,
      incomplete: evidence.incomplete || truncated || Boolean(markers?.unresolved), truncated,
      brand: str(input.brand), comparisonDomains: input.comparisonDomains,
    });
    if (consumer || receipt) result.observations.push({
      kind: 'collection-receipt', label: 'Supplier requests', value: supplierRequests,
      details: { engine, method: 'search-surface', supplierSearchId, observedAt, supplierRequests,
        searchSubmissions: 1, ...(receipt ? { linkResolution: receipt } : {}),
        ...(markers ? { reportedClaimEnds: markers } : {}),
        ...(engine === 'chatgpt' ? { webSearchRequested: true,
          webSearchPerformed: typeof response.is_web_search_performed === 'boolean' ? response.is_web_search_performed : null,
          truncated: typeof response.is_truncated === 'boolean' ? response.is_truncated : null } : {}),
      },
    });
    return result;
  },
};
