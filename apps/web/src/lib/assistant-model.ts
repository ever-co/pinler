import { createHash } from 'node:crypto';
import { isResearchIntent, researchQuestions, type ResearchIntent } from './chat-types';
type Profile = { endpoint: URL; model: string };

export function modelFor(token: string): Profile | null {
  return profileFrom(process.env.PINLER_CHAT_MODELS, createHash('sha256').update(token).digest('hex'));
}

export function workspaceModel(workspaceRef: string | null): Profile | null {
  return workspaceRef ? profileFrom(process.env.PINLER_CHAT_WORKSPACES, workspaceRef) : null;
}

function profileFrom(value: string | undefined, key: string): Profile | null {
  if (!value || !/^[a-f0-9]{64}$/.test(key)) return null;
  try {
    const profiles = JSON.parse(value);
    if (!profiles || typeof profiles !== 'object' || Array.isArray(profiles) || !Object.hasOwn(profiles, key)) return null;
    const match = profiles[key];
    if (
      !match ||
      typeof match.model !== 'string' ||
      !match.model.trim() ||
      match.model.length > 200 ||
      typeof match.origin !== 'string'
    )
      return null;
    const origin = new URL(match.origin);
    const loopback = ['127.0.0.1', '[::1]', 'localhost'].includes(origin.hostname);
    if (
      origin.username ||
      origin.password ||
      origin.pathname !== '/' ||
      origin.search ||
      origin.hash ||
      !(origin.protocol === 'https:' || (loopback && origin.protocol === 'http:'))
    )
      return null;
    return { endpoint: new URL('/api/chat', origin), model: match.model };
  } catch {
    return null;
  }
}

export async function selectResearch(
  profile: Profile,
  question: string,
  previous: string[]
): Promise<{ action: ResearchIntent; term: string }> {
  const choices = [...Object.keys(researchQuestions), 'find'];
  const system =
    'Select one research operation for the most recent user question. newResearch opens a form to start a new provider operation, including an audit, keyword lookup, rank or answer check. The analyst selects the settings and confirms the estimate. visibility summarizes rankings and citation coverage. ' +
    'topicGaps finds buyer questions where a complete source list cites a competing site and omits the project. ' +
    'auditHistory reads recent site audit scope, coverage and findings. actions lists recommendations, runs lists research history, ' +
    'watchlist lists saved checks, briefs lists research briefs, and find searches observed evidence. For find, return a short literal ' +
    'search term found in the question. For other actions return an empty term. Return only the specified JSON.';
  const response = await fetch(profile.endpoint, {
    method: 'POST',
    redirect: 'error',
    cache: 'no-store',
    signal: AbortSignal.timeout(20_000),
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      model: profile.model,
      stream: false,
      format: {
        type: 'object',
        properties: { action: { type: 'string', enum: choices }, term: { type: 'string' } },
        required: ['action', 'term'],
        additionalProperties: false
      },
      messages: [
        { role: 'system', content: system },
        ...previous.map((content) => ({ role: 'user', content })),
        { role: 'user', content: question }
      ],
      options: { temperature: 0, num_predict: 100 }
    })
  });
  if (!response.ok) throw new Error('The workspace model is unavailable.');
  const data = await response.json();
  if (typeof data.message?.content !== 'string' || data.message.content.length > 1200)
    throw new Error('Invalid research selection.');
  const selection = JSON.parse(data.message.content);
  if (
    !isResearchIntent(selection.action) ||
    typeof selection.term !== 'string' ||
    selection.term.length > 160 ||
    (selection.action === 'find' &&
      (!selection.term.trim() || !question.toLowerCase().includes(selection.term.trim().toLowerCase())))
  )
    throw new Error('Invalid research selection.');
  return { action: selection.action, term: selection.term.trim() };
}
