import { z } from 'zod';
import { projectHost, textField, type Context, type ResearchPlugin, type Result } from './contracts.js';

import { comparisonField, explainCitations, type Citation, type SourcePassages } from './citations.js';

export interface AnswerLocale {
  market: string | null;
  language: string | null;
  projectMarket: string;
  projectLanguage: string;
  requestedCountry: string | null;
  marketSource: string;
  languageSource: string;
  detectedLocation?: string;
}

export function unreportedAnswerLocale(ctx: Context): AnswerLocale {
  return { market: null, language: null, projectMarket: ctx.market, projectLanguage: ctx.language,
    requestedCountry: null, marketSource: 'not reported', languageSource: 'not reported' };
}

export function analyzeAnswer(
  ctx: Context,
  sample: {
    prompt: string;
    engine: string;
    answer: string;
    brand?: string;
    citations?: Citation[];
    sourcePassages?: SourcePassages;
    incomplete?: boolean;
    truncated?: boolean;
    comparisonDomains?: unknown;
    method: 'import' | 'model-api' | 'search-surface';
    model?: string;
    requestedModel?: string;
    supplierSearchId?: string;
    observedAt?: string;
    localization?: AnswerLocale;
  },
): Result {
  const { answer, prompt, engine, method, model, observedAt } = sample;
  const domain = projectHost(ctx),
    brand = sample.brand?.trim() || domain;
  const details = {
    engine, method, model,
    ...(model ? { modelSource: method === 'import' ? 'import' : 'provider' } : {}),
    ...(sample.requestedModel ? { requestedModel: sample.requestedModel } : {}),
    ...(sample.supplierSearchId ? { supplierSearchId: sample.supplierSearchId } : {}),
    ...(sample.truncated ? { truncated: true } : {}),
    observedAt, prompt, ...(sample.localization ?? { market: ctx.market, language: ctx.language }),
  };
  const result: Result = {
    observations: [{ kind: 'answer', label: prompt, value: answer, details }],
    recommendations: [],
  };
  // Link destinations are evidence of citations. Count only the visible wording when measuring mentions.
  const normalized = answer
    .replace(/\[([^\]]*)\]\(https?:\/\/[^\s)]*\)/gi, '$1')
    .replace(/https?:\/\/[^\s<>]+/gi, '')
    .normalize('NFKC')
    .toLocaleLowerCase();
  const needle = brand
    .normalize('NFKC')
    .toLocaleLowerCase()
    .replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const mentioned = new RegExp('(?:^|[^\\p{L}\\p{N}])' + needle + '(?:$|[^\\p{L}\\p{N}])', 'u').test(
    normalized,
  );
  result.observations.push({
    kind: 'mention',
    label: brand,
    value: mentioned ? 1 : sample.truncated ? null : 0,
    details: { ...details, match: 'case-insensitive literal phrase' },
  });
  const sources = sample.citations ?? [];
  const citations = explainCitations(answer, domain, sample.comparisonDomains, sources, sample.sourcePassages);
  const owned = new Set(citations.filter((c) => c.owned).map((c) => c.url));
  for (const c of citations) {
    result.observations.push({
      kind: 'citation',
      label: c.title,
      value: c.excerpt || c.url,
      url: c.url,
      details: {
        ...details,
        owned: c.owned,
        relationship: c.relationship,
        matchedDomain: c.matchedDomain,
        attachment: c.attachment,
        passages: c.passages,
        passageCount: c.passageCount,
        start: c.start, end: c.end,
      },
    });
  }
  const invalid = sources.length - citations.length;
  const coverage =
    sample.citations === undefined ? 'not supplied' : invalid || sample.incomplete ? 'partial' : 'supplied';
  const id =
    result.observations.push({
      kind: 'cited-pages',
      label: 'Distinct project URLs cited',
      value: coverage === 'supplied' || owned.size ? owned.size : null,
      details: {
        ...details,
        coverage,
        invalidSources: invalid,
        countKind: coverage === 'partial' ? 'minimum observed' : undefined,
      },
    }) - 1;
  if (citations.length && !owned.size && coverage === 'supplied')
    result.recommendations.push({
      title: 'Compare the cited sources for this buyer question',
      reason:
        'This answer cites other sources. Review the linked claims and check whether a relevant project page already answers the question.',
      evidence: [
        0,
        id,
        ...result.observations
          .map((o, i) => (o.kind === 'citation' ? i : -1))
          .filter((i) => i >= 0)
          .slice(0, 6),
      ],
    });
  return result;
}
export const answerEvidence: ResearchPlugin = {
  version: 1,
  id: 'answer-evidence',
  name: 'Answer evidence import',
  configured: () => true,
  operations: {
    answers: {
      sampleFields: ['answer', 'citations', 'observedAt'],
      description:
        'Analyze a captured answer and its cited sources. Omit citations when the source did not expose them.',
      fields: [
        textField('prompt', 'Buyer question', true),
        textField('engine', 'Observed answer engine', true),
        textField('model', 'Observed model (if supplied by the engine)'),
        { name: 'answer', label: 'Captured answer', type: 'textarea', required: true },
        { name: 'citations', label: 'Citation URLs (one per line)', type: 'textarea' },
        textField('brand', 'Brand name to match'),
        comparisonField,
        textField('observedAt', 'Observation time (ISO 8601)'),
      ],
    },
  },
  async run(_cap, input, ctx) {
    const s = z
      .object({
        prompt: z.string().trim().min(1).max(4000),
        engine: z.string().trim().min(1).max(100),
        model: z.string().trim().max(200).optional().transform((value) => value || undefined),
        answer: z
          .string()
          .min(1)
          .max(200000)
          .refine((text) => Boolean(text.trim())),
        citations: z.union([z.string().max(80000), z.array(z.unknown()).max(300)]).optional(),
        brand: z.string().max(200).optional(),
        observedAt: z.iso.datetime({ offset: true }).optional(),
      })
      .parse(input);
    const citations =
      typeof s.citations === 'string'
        ? s.citations
            .split(/\r?\n/)
            .map((x) => x.trim())
            .filter(Boolean)
            .map((url) => ({ url }))
        : s.citations?.map((value): Citation =>
            typeof value === 'string'
              ? { url: value }
              : typeof value === 'object' && value !== null
                ? (value as Citation)
                : {},
          );
    return analyzeAnswer(ctx, {
      ...s,
      citations,
      comparisonDomains: input.comparisonDomains,
      method: 'import',
    });
  },
};
