import { z } from 'zod';
import { textField, type Input, type Operation, type Observation, type Result } from './contracts.js';
import { obj, type Row } from './vendor-utils.js';

type MarketCapability = 'market-sources' | 'market-history';
const platform = { name: 'platform', label: 'Indexed answer platform', type: 'select' as const, options: ['google', 'chat_gpt'] };
const location = { name: 'locationCode', label: 'Provider location code (optional)', type: 'number' as const };
export const marketOperations: Record<MarketCapability, Operation> = {
  'market-sources': { metered: true, metering: 'per-call', description: 'Find the domains cited in indexed answers to questions about a topic.',
    fields: [textField('keyword', 'Buyer topic', true), platform, location] },
  'market-history': { metered: true, metering: 'per-call', description: 'Track monthly source mentions for a domain in an answer index.',
    fields: [textField('target', 'Source domain (defaults to this project)'), platform, location,
      textField('dateFrom', 'Start date (YYYY-MM-DD)'), textField('dateTo', 'End date (YYYY-MM-DD)')] },
};

const firstDate = '2025-08-01';
function dateBound(value: unknown) {
  if (value === undefined || value === '') return undefined;
  const date = z.iso.date().parse(value);
  if (date < firstDate || date > new Date().toISOString().slice(0, 10))
    throw new Error('Choose a date between August 1, 2025 and today.');
  return date;
}

function marketCriteria(capability: MarketCapability, input: Input) {
  const platform = z.enum(['google', 'chat_gpt']).default('google').parse(input.platform);
  if (input.locationCode !== undefined) {
    const code = z.coerce.number().int().positive().parse(input.locationCode);
    if (platform === 'chat_gpt' && code !== 2840) throw new Error('The supplier ChatGPT index covers the United States in English.');
  }
  if (capability === 'market-sources') {
    const term = z.string().trim().min(1).max(250).parse(input.keyword);
    // The supplier decodes percent escapes and plus signs even inside the JSON keyword field.
    const keyword = term.replaceAll('%', '%25').replaceAll('+', '%2B');
    return { platform, internal_list_limit: 10, target: [{ keyword, search_filter: 'include', search_scope: ['question'], match_type: 'word_match' }] };
  }
  const domain = input.target === undefined ? undefined : z.hostname().max(63).parse(z.string().trim().toLowerCase().parse(input.target).replace(/^www\./, ''));
  const from = dateBound(input.dateFrom), to = dateBound(input.dateTo);
  if (from && to && from > to) throw new Error('Choose an end date on or after the start date.');
  return { platform, target: [{ domain, search_filter: 'include', search_scope: ['sources'], include_subdomains: true }],
    ...(from && { date_from: from }), ...(to && { date_to: to }) };
}

export function marketCalls(capability: string, input: Input) {
  if (capability !== 'market-sources' && capability !== 'market-history') throw new Error('Unknown market index operation.');
  marketCriteria(capability, input);
  return 1;
}

export function marketRequest(capability: MarketCapability, input: Input, locale: Input, projectDomain: string) {
  const target = capability === 'market-history' ? { target: projectDomain, ...input } : input;
  const criteria = marketCriteria(capability, target);
  if (criteria.platform === 'chat_gpt' && (locale.language_code !== 'en' ||
    (locale.location_code !== 2840 && locale.location_name !== 'United States')))
    throw new Error('The supplier ChatGPT index covers the United States in English.');
  const endpoint = capability === 'market-sources' ? 'target_metrics' : 'historical';
  return { path: 'ai_optimization/llm_mentions/' + endpoint + '/live', body: { ...locale, ...criteria } };
}

const count = z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER).nullable();
const metrics = z.object({ mentions: count, ai_search_volume: count.nullish() });
const monthRow = z.object({ year: z.number().int().min(2000).max(9999), month: z.number().int().min(1).max(12), metrics });
const sourceRow = metrics.extend({ key: z.hostname() });
function invalid(): never { throw new Error('The supplier returned an inconsistent market index result.'); }
export function marketResult(capability: MarketCapability, input: Input, request: Input, task: Row): Result {
  const echo = obj(task.data);
  for (const key of ['platform', 'location_code', 'location_name', 'language_code', 'date_from', 'date_to']) {
    if (request[key] !== undefined && echo[key] !== undefined && request[key] !== echo[key]) invalid();
  }
  const requested = obj((request.target as unknown[])[0]);
  if (echo.target !== undefined) {
    if (!Array.isArray(echo.target) || echo.target.length !== 1) invalid();
    const observed = obj(echo.target[0]);
    for (const field of ['keyword', 'domain', 'search_scope', 'search_filter', 'include_subdomains', 'match_type']) {
      if (requested[field] === undefined) continue;
      if (field === 'keyword' && observed.keyword === String(input.keyword).trim()) continue;
      if (JSON.stringify(requested[field]) !== JSON.stringify(observed[field])) invalid();
    }
  }
  const source = { taskId: z.string().trim().min(1).parse(task.id), scope: 'supplier-answer-index',
    platform: request.platform, location: request.location_code ?? request.location_name, language: request.language_code,
    ...(capability === 'market-sources' ? { keyword: String(input.keyword).trim() } : {
      target: requested.domain, includeSubdomains: true, dateFrom: request.date_from ?? null, dateTo: request.date_to ?? null,
    }) };
  let observations: Observation[] = [];
  let outsidePeriod = 0;
  if (task.status_code === 40102) {
    if (task.result != null && (!Array.isArray(task.result) || task.result.length)) invalid();
  } else {
    if (!Array.isArray(task.result) || task.result.length !== 1) invalid();
    const data = obj(task.result[0]);
    if (capability === 'market-sources') {
      const domains = z.array(sourceRow).max(10).parse(obj(data.aggregated_metrics).sources_domain);
      observations = domains.map(row => ({ kind: 'market-source-domain', label: row.key.toLowerCase(),
        value: row.mentions, details: { ...source, aiSearchVolume: row.ai_search_volume ?? null } }));
    } else {
      const months = z.array(monthRow).parse(data.items === null && data.items_count === 0 ? [] : data.items);
      if (data.items_count !== months.length) invalid();
      const from = String(request.date_from ?? firstDate).slice(0, 7);
      const to = String(request.date_to ?? new Date().toISOString()).slice(0, 7);
      observations = months.map(row => ({ kind: 'market-mention-month', label: row.year + '-' + String(row.month).padStart(2, '0'),
        value: row.metrics.mentions, details: { ...source, aiSearchVolume: row.metrics.ai_search_volume ?? null } }))
        .filter(row => row.label >= from && row.label <= to)
        .sort((a, b) => a.label.localeCompare(b.label));
      outsidePeriod = months.length - observations.length;
    }
  }
  if (new Set(observations.map(row => row.label)).size !== observations.length) invalid();
  const returnedRows = observations.length;
  observations.push({ kind: 'collection-receipt', label: 'Supplier requests', value: 1, details: { ...source,
    status: task.status_code, attemptedCalls: 1, returnedRows, ...(capability === 'market-sources' ? { rowLimit: 10 } : { outsidePeriod }) } });
  const recommendations = capability === 'market-sources' && returnedRows ? [{
    title: 'Review the sources cited for this topic', reason: 'Inspect relevant publishers and run a source-domain history check to see how their indexed mentions changed.',
    evidence: Array.from({ length: Math.min(3, returnedRows) }, (_, i) => i),
  }] : [];
  return { observations, recommendations };
}
