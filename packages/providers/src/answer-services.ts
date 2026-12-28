import { z } from 'zod';
import { analyzeAnswer, unreportedAnswerLocale, type AnswerLocale } from './answers.js';
import { comparisonField, joinAnnotatedAnswer, numberedSourcePassages, type Citation, type SourcePassages } from './citations.js';
import { credential, textField, type Context, type ResearchPlugin } from './contracts.js';
import { jsonRequest, num, obj, rows, str, type Row } from './vendor-utils.js';

interface Sample {
  answer: string;
  citations?: Citation[];
  sourcePassages?: SourcePassages;
  incomplete?: boolean;
  model?: string;
  requestedModel?: string;
  localization?: AnswerLocale;
  cost?: number;
}
type ReadAnswer = (prompt: string, key: string, ctx: Context) => Promise<Sample>;
function sources(raw: unknown): Citation[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  return raw.map((item) => {
    const source = obj(item);
    return { url: source.url, title: source.title, excerpt: source.snippet };
  });
}
function request(url: string, headers: Record<string, string>, body: Row, provider: string) {
  return jsonRequest(
    url,
    {
      method: 'POST',
      headers: { ...headers, 'content-type': 'application/json' },
      body: JSON.stringify(body),
    },
    provider,
  );
}
function engine(id: string, name: string, env: string, read: ReadAnswer): ResearchPlugin {
  return {
    version: 1,
    id,
    name,
    credentialFields: [{ name: 'apiKey', label: 'API key', secret: true, required: true }],
    configured: (ctx) => Boolean(credential(ctx, 'apiKey', env)),
    operations: {
      answers: {
        description: 'Sample a research answer through the ' + name + ' API and inspect its evidence.',
        metered: true,
        fields: [
          textField('prompt', 'Buyer question', true),
          textField('brand', 'Brand name to match'),
          comparisonField,
        ],
      },
    },
    async run(_cap, input, ctx) {
      const prompt = z.string().trim().min(1).max(4000).parse(input.prompt);
      const sample = await read(prompt, credential(ctx, 'apiKey', env)!, ctx);
      if (!sample.answer.trim()) throw new Error('No readable answer was returned.');
      const result = analyzeAnswer(ctx, {
        ...sample,
        prompt,
        engine: id,
        method: 'model-api',
        brand: str(input.brand),
        comparisonDomains: input.comparisonDomains,
      });
      if (sample.cost !== undefined) result.cost = { currency: 'USD', amount: sample.cost };
      return result;
    },
  };
}
export const exa = engine('exa-answer', 'Exa Answer', 'EXA_API_KEY', async (prompt, key, ctx) => {
  const data = await request(
    'https://api.exa.ai/answer',
    { 'x-api-key': key },
    { query: prompt, stream: false },
    'Exa',
  );
  return {
    answer: str(data.answer),
    localization: unreportedAnswerLocale(ctx),
    citations: sources(data.citations),
    cost: num(obj(data.costDollars).total) ?? undefined,
  };
});
export const you = engine('you-research', 'You.com Research', 'YOU_API_KEY', async (prompt, key, ctx) => {
  const data = await request(
    'https://api.you.com/v1/research',
    { 'x-api-key': key },
    { input: prompt, research_effort: 'lite' },
    'You.com',
  );
  const output = obj(data.output);
  const answer = str(output.content);
  const citations = Array.isArray(output.sources) ? output.sources.map(raw => {
    const source = obj(raw);
    const firstSnippet = Array.isArray(source.snippets) ? source.snippets.find(s => typeof s === 'string' && s.trim()) : undefined;
    return { url: source.url, title: source.title, excerpt: firstSnippet ?? source.snippet };
  }) : undefined;
  return { answer, citations, localization: unreportedAnswerLocale(ctx),
    ...numberedSourcePassages(answer, citations?.length ?? 0) };
});
export const grok = engine('grok-search', 'Grok Web Search', 'XAI_API_KEY', async (prompt, key, ctx) => {
  const model = credential(ctx, 'model', 'XAI_MODEL');
  if (!model) throw new Error('Configure a Grok model that supports web search.');
  const data = await request(
    'https://api.x.ai/v1/responses',
    { authorization: 'Bearer ' + key },
    { model, input: [{ role: 'user', content: prompt }], tools: [{ type: 'web_search' }] },
    'xAI',
  );
  const parts = rows(data.output)
    .filter((x) => x.type === 'message')
    .flatMap((x) => rows(x.content))
    .filter((x) => x.type === 'output_text');
  const sample = joinAnnotatedAnswer(
    parts.map((p) => ({ text: str(p.text), annotations: p.annotations })),
    '\n',
    'xai',
  );
  return { ...sample, model: str(data.model).trim() || undefined, requestedModel: model,
    localization: unreportedAnswerLocale(ctx) };
});
grok.credentialFields!.push({ name: 'model', label: 'Search-enabled model', secret: false, required: true });
grok.configured = (ctx) =>
  Boolean(credential(ctx, 'apiKey', 'XAI_API_KEY') && credential(ctx, 'model', 'XAI_MODEL'));
export const brave = engine('brave-answers', 'Brave Answers', 'BRAVE_API_KEY', async (prompt, key, ctx) => {
  const response = await fetch('https://api.search.brave.com/res/v1/chat/completions', {
    method: 'POST',
    headers: { 'content-type': 'application/json', authorization: 'Bearer ' + key },
    body: JSON.stringify({
      model: 'brave',
      messages: [{ role: 'user', content: prompt }],
      stream: true,
      country: ctx.market,
      language: ctx.language,
      enable_citations: true,
    }),
    redirect: 'error',
    signal: AbortSignal.timeout(90000),
  });
  if (!response.ok) throw new Error('Brave Answers returned HTTP ' + response.status + '.');
  const reader = response.body?.getReader();
  if (!reader) throw new Error('Brave Answers returned no stream.');
  const decoder = new TextDecoder();
  let data = '',
    bytes = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      bytes += value.length;
      if (bytes > 2_000_000) throw new Error('Answer exceeds the collection limit.');
      data += decoder.decode(value, { stream: true });
    }
    data += decoder.decode();
  } finally {
    await reader.cancel();
  }
  let body = '',
    finished = false;
  const reportedModels = new Set<string>();
  for (const line of data.split(/\r?\n/)) {
    if (!line.startsWith('data:')) continue;
    const payload = line.slice(5).trim();
    if (payload === '[DONE]') {
      finished = true;
      continue;
    }
    if (!payload) continue;
    const chunk = obj(JSON.parse(payload));
    if (chunk.error) throw new Error('The answer stream reported a failure.');
    const model = str(chunk.model).trim();
    if (model) reportedModels.add(model);
    for (const choice of rows(chunk.choices)) {
      body += str(obj(choice.delta).content);
      if (choice.finish_reason === 'stop') finished = true;
    }
  }
  if (!finished) throw new Error('The answer stream ended before completion.');
  const citations: Citation[] = [];
  let cost: number | undefined;
  const answer = body.replace(
    /<(citation|usage)>([\s\S]*?)<\/\1>/g,
    (_match, kind: string, payload: string) => {
      let item: Row;
      try {
        item = obj(JSON.parse(payload));
      } catch {
        if (kind === 'citation') citations.push({});
        return '';
      }
      if (kind === 'citation') citations.push(...(sources([item]) ?? []));
      else cost = num(item['X-Request-Total-Cost']) ?? undefined;
      return '';
    },
  );
  return {
    answer, citations: citations.length ? citations : undefined,
    model: reportedModels.size === 1 ? [...reportedModels][0] : undefined,
    requestedModel: 'brave', cost,
  };
});
