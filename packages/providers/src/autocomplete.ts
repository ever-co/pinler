import { z } from 'zod';
import { textField, type Context, type Input, type Observation, type Operation, type Result } from './contracts.js';
import { num, obj, receiptTime, str, type Row } from './vendor-utils.js';

export const autocompleteOperation: Operation = {
  metered: true,
  metering: 'per-call',
  description: 'Discover the search phrases Google suggests for a seed keyword in a country and language.',
  fields: [
    textField('keyword', 'Seed keyword', true),
    textField('country', 'Country code (defaults to the project country)'),
  ],
};

type Submit = (params: Record<string, string>) => Promise<{ data: Row; archiveReads: number }>;

export async function collectAutocomplete(input: Input, ctx: Context, submit: Submit): Promise<Result> {
  const keyword = z.string().trim().min(1).max(100).parse(input.keyword);
  const country = z.string().trim().regex(/^[a-z]{2}$/i, 'Choose a two-letter country for autocomplete.')
    .parse(input.country === undefined || input.country === '' ? ctx.market : input.country).toUpperCase();
  const { data, archiveReads } = await submit({
    engine: 'google_autocomplete', client: 'chrome', q: keyword, gl: country.toLowerCase(), hl: ctx.language,
  });
  const metadata = obj(data.search_metadata);
  if (data.error || str(metadata.status).toLowerCase() !== 'success')
    throw new Error('The search supplier could not complete the autocomplete request. Check the connection and allowance.');

  const context = { method: 'autocomplete', country, language: ctx.language, client: 'chrome',
    supplierSearchId: str(metadata.id).trim() || undefined, observedAt: receiptTime(metadata) };
  const supplied = Array.isArray(data.suggestions) ? data.suggestions : null;
  const observations: Observation[] = [];
  for (const [index, raw] of (supplied ?? []).entries()) {
    const row = obj(raw), label = str(row.value).trim();
    if (!label) continue;
    observations.push({
      kind: 'keyword-suggestion', label, value: null,
      details: { ...context, resultOrder: index + 1, supplierRelevance: num(row.relevance),
        suggestionType: typeof row.type === 'string' || typeof row.type === 'number' ? row.type : null },
    });
  }
  return {
    observations: [{
      kind: 'keyword-discovery', label: keyword, value: supplied ? observations.length : null,
      details: { ...context, returned: supplied?.length ?? null,
        coverage: !supplied ? 'unknown' : supplied.length === observations.length ? 'supplied' : 'partial',
        searchSubmissions: 1, archiveReads },
    }, ...observations],
    recommendations: [],
  };
}
