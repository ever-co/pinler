// The operator's own chat model, on any endpoint that serves the common /chat/completions format.
type ModelConfig = { endpoint: URL; model: string; key: string | undefined };
export type Idea = { text: string; length: number; fits: boolean };

export function modelConfig(): ModelConfig | null {
  const base = process.env.PINLER_PUBLIC_TOOLS_MODEL_URL?.trim();
  const model = process.env.PINLER_PUBLIC_TOOLS_MODEL?.trim();
  if (!base || !model) return null;
  if (model.length > 200) return null;
  let endpoint: URL;
  try {
    endpoint = new URL(base.replace(/\/+$/, '') + '/chat/completions');
  } catch {
    return null;
  }
  const loopback = ['127.0.0.1', '[::1]', 'localhost'].includes(endpoint.hostname);
  const secure = endpoint.protocol === 'https:';
  const localHttp = loopback && endpoint.protocol === 'http:';
  const credentialsInUrl = Boolean(endpoint.username || endpoint.password);
  const allowedScheme = secure || localHttp;
  if (credentialsInUrl || !allowedScheme) return null;
  return { endpoint, model, key: process.env.PINLER_PUBLIC_TOOLS_MODEL_KEY || undefined };
}

function unquote(line: string): string {
  return line.replace(/^\s*(?:[-*•]|\d+[.)])\s*/, '').replace(/^["'“]+|["'”]+$/g, '').trim();
}

function parsedIdeas(content: string): unknown[] {
  const json = /\{[\s\S]*\}/.exec(content);
  if (json) {
    try {
      const ideas = JSON.parse(json[0]).ideas;
      if (Array.isArray(ideas)) return ideas;
    } catch {
      // Not JSON after all: read it line by line below.
    }
  }
  return content.split('\n');
}

export function readIdeas(content: string, count: number, fits: (text: string) => boolean): Idea[] {
  const seen = new Set<string>();
  const ideas: Idea[] = [];
  for (const raw of parsedIdeas(content)) {
    if (typeof raw !== 'string') continue;
    const text = unquote(raw).replace(/\s+/g, ' ');
    const key = text.toLowerCase();
    const unusable = !text || text.length > 300;
    if (unusable || seen.has(key)) continue;
    seen.add(key);
    ideas.push({ text, length: text.length, fits: fits(text) });
    if (ideas.length >= count) break;
  }
  return ideas;
}

export async function askModel(config: ModelConfig, system: string, user: string): Promise<string> {
  const headers: Record<string, string> = { 'content-type': 'application/json' };
  if (config.key) headers.authorization = 'Bearer ' + config.key;
  const response = await fetch(config.endpoint, {
    method: 'POST',
    headers,
    redirect: 'error',
    signal: AbortSignal.timeout(30_000),
    body: JSON.stringify({
      model: config.model,
      temperature: 0.7,
      max_tokens: 700,
      messages: [{ role: 'system', content: system }, { role: 'user', content: user }],
    }),
  });
  if (!response.ok) throw new Error('The model returned HTTP ' + response.status + '.');
  const data = await response.json() as { choices?: { message?: { content?: unknown } }[] };
  const content = data.choices?.[0]?.message?.content;
  if (typeof content !== 'string' || !content.trim()) throw new Error('The model returned no text.');
  return content;
}
