import { z } from 'zod';
import type { Context } from './contracts.js';
import { obj, str, type Row } from './vendor-utils.js';
import type { Citation } from './citations.js';

export const answerEngines = z.enum(['google_ai_mode', 'chatgpt', 'gemini']);
type Consumer = Exclude<z.infer<typeof answerEngines>, 'google_ai_mode'>;
export const countryCode = z.string().trim().regex(/^[a-z]{2}$/i, 'Choose a two-letter country for this answer surface.');

export function selectedAnswerEngine(value: unknown) {
  return answerEngines.default('google_ai_mode').parse(value === '' ? undefined : value);
}

export function setConsumerParams(params: URLSearchParams, engine: Consumer, ctx: Context, country?: string) {
  const parameter = engine === 'chatgpt' ? 'country' : 'gl';
  params.set(parameter, countryCode.parse(country ?? ctx.market).toLowerCase());
  if (engine === 'chatgpt') params.set('web_search', 'true');
}

export function consumerLocale(engine: Consumer, query: URLSearchParams, data: Row, ctx: Context) {
  const parameters = obj(data.search_parameters);
  if (parameters.engine !== undefined && parameters.engine !== engine)
    throw new Error('SearchApi returned a receipt for another answer surface.');
  if (parameters.q !== undefined && parameters.q !== query.get('q'))
    throw new Error('SearchApi returned a receipt for another question.');
  const response = obj(data.response_metadata);
  const parameter = engine === 'chatgpt' ? 'country' : 'gl';
  const returned = str(parameters[parameter]).trim();
  const market = /^[a-z]{2}$/i.test(returned) ? returned.toUpperCase() : null;
  const language = engine === 'gemini' ? str(response.language).trim() || null : null;
  const detectedLocation = engine === 'gemini' ? str(response.detected_location).trim() : '';
  return {
    market, language, projectMarket: ctx.market, projectLanguage: ctx.language,
    requestedCountry: query.get(parameter)?.toUpperCase() ?? null,
    marketSource: market ? 'supplier search parameters' : 'not reported',
    languageSource: language ? 'supplier response metadata' : 'not reported',
    ...(detectedLocation ? { detectedLocation } : {}),
  };
}

// The supplier reports a claim's end in its original Markdown. It supplies no start
// or Unicode indexing unit. Keep its original index without synthesizing a text span.
export function chatgptMarkers(raw: unknown, markdown: string, sources: Citation[] | undefined,
  sourceOrdinals: ReadonlyMap<number, number | null>) {
  if (!Array.isArray(raw)) return undefined;
  const positions: { characterOffset: number; sourceOrdinal: number; url: string }[] = [];
  let valid = 0, unresolved = 0;
  for (const entry of raw) {
    const marker = obj(entry), offset = marker.index;
    if (typeof offset !== 'number' || !Number.isSafeInteger(offset) || offset < 1 || offset > markdown.length ||
        !Array.isArray(marker.source_indexes) || !marker.source_indexes.length) {
      unresolved++;
      continue;
    }
    for (const ordinal of new Set(marker.source_indexes)) {
      // Match the documented array position only when the explicit, unique source ID agrees.
      const url = Number.isSafeInteger(ordinal) && sourceOrdinals.get(ordinal) === ordinal ? sources?.[ordinal]?.url : undefined;
      if (typeof url !== 'string') { unresolved++; continue; }
      valid++;
      if (positions.length < 100) positions.push({ characterOffset: offset, sourceOrdinal: ordinal, url });
    }
  }
  return { positions, valid, unresolved };
}
