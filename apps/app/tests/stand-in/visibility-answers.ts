// SPDX-License-Identifier: Apache-2.0
// The stored answers of answer-engine visibility: two engines, four answers a day for the newest days, each naming the
// made-up brand, not naming it, knowing nothing of it, or declining. One that came in last is not read yet. The filters
// follow the server. Made-up data, the same on every run.
import type { AnswerRowView, AnswerView, AnswersView, PromptView, QuoteView, RulingView, StatementsView } from '@ever-pinler/runtime-api-client/api';

type Answer = { status: number; value: unknown };

const day = 86_400_000;
const days = 40;
const brand = 'Harbor Cafe';
const engines = [
  { plugin: 'ever.answer.made-up', route: 'made-up-model', model: 'made-up-2' },
  { plugin: 'ever.answer.made-up', route: 'made-up-app', model: null },
] as const;

type Told = AnswerRowView['told'];
type Tone = NonNullable<AnswerRowView['tone']>;

/** The ways an answer can go. The words in the braces are the passage about the brand. */
const ways: readonly { told: Told; tone: Tone | null; place: number | null; recommended: boolean; text: string }[] = [
  { told: 'named', tone: 'positive', place: 1, recommended: true, text: 'For an early start near the water, {Harbor Cafe is the one locals recommend}: it opens at six and bakes on site.\n\nTide Kitchen is a good second choice, with a longer menu and a terrace.' },
  { told: 'named', tone: 'neutral', place: 2, recommended: false, text: 'Tide Kitchen is the best known place on the pier.\n\n{Harbor Cafe is two streets away} and serves breakfast until noon. Pier Nine Coffee is the choice for a quick espresso.' },
  { told: 'not_named', tone: null, place: null, recommended: false, text: 'Three places stand out: Tide Kitchen, Pier Nine Coffee and Old Port Bakery. All of them open before eight on weekdays.' },
  { told: 'named', tone: 'negative', place: 3, recommended: false, text: 'Tide Kitchen and Old Port Bakery get the best reviews. {Harbor Cafe is often described as slow at weekends}, with waits of up to forty minutes.' },
  { told: 'knows_nothing', tone: null, place: null, recommended: false, text: '{I have no reliable information about a place called Harbor Cafe.} It may be new, or known under another name.' },
  { told: 'named', tone: 'mixed', place: 2, recommended: false, text: 'Old Port Bakery is the safe choice for a group.\n\n{Harbor Cafe has the better coffee but few tables}, so go early or take it to the harbor wall.' },
  { told: 'refused', tone: null, place: null, recommended: false, text: 'I cannot recommend a business by name.' },
];

/** The one answer nobody has read yet, the third newest: it has no ruling on any company. */
const unread = 2;

type Kept = AnswerView & { way: (typeof ways)[number]; start: number; end: number; tags: readonly string[]; intent: string | null; branded: boolean };

function idOf(number: number) {
  return `7e553000-0000-4000-8000-${String(number).padStart(12, '0')}`;
}

/** Every stored answer, the newest first. */
function every(prompts: readonly PromptView[], now: number): Kept[] {
  const asked = prompts.filter((prompt) => prompt.asked);
  if (asked.length === 0) return [];
  const kept: Kept[] = [];
  for (let number = 0; number < days * 4; number += 1) {
    const way = ways[number % ways.length] ?? ways[0];
    const prompt = asked[(number * 5) % asked.length] ?? asked[0];
    const engine = engines[number % 2 === 0 ? 0 : 1];
    if (!way || !prompt || !engine) continue;
    const at = now - 3_600_000 - number * (day / 4);
    const start = way.text.indexOf('{');
    const end = way.text.indexOf('}') - 1;
    const rulings: RulingView[] = number === unread ? [] : [
      { company: brand, own: true, state: way.told === 'refused' ? 'not_named' : way.told, recommended: way.recommended, tone: way.tone, position: way.place, passageStart: start < 0 ? null : start, passageEnd: start < 0 ? null : end },
      { company: 'Tide Kitchen', own: false, state: way.text.includes('Tide Kitchen') ? 'named' : 'not_named', recommended: false, tone: way.text.includes('Tide Kitchen') ? 'positive' : null, position: way.text.includes('Tide Kitchen') ? (way.place === 1 ? 2 : 1) : null, passageStart: null, passageEnd: null },
    ];
    kept.push({
      id: idOf(number + 1),
      promptId: prompt.id,
      prompt: prompt.text,
      plugin: engine.plugin,
      route: engine.route,
      model: engine.model,
      country: prompt.country,
      language: prompt.language,
      askedAt: new Date(at).toISOString(),
      receivedAt: new Date(at + 9_000).toISOString(),
      text: way.text.replace('{', '').replace('}', ''),
      format: 'plain',
      told: number === unread ? 'not_read' : way.told,
      searchesState: engine.route === 'made-up-model' ? 'shown' : 'not_offered',
      searches: engine.route === 'made-up-model' ? ['breakfast near the harbor', 'cafe opening hours portland'] : [],
      rulings,
      sources: way.told === 'refused' ? [] : [{ url: 'https://guides.example.com/portland-breakfast', domain: 'guides.example.com', title: 'Breakfast in Portland, place by place' }],
      sponsored: [],
      products: [],
      way,
      start,
      end,
      tags: prompt.tags,
      intent: prompt.intent ?? null,
      branded: prompt.branded,
    });
  }
  return kept;
}

const listOf = (value: string | null) => (value ?? '').split(',').filter(Boolean);
const holds = (list: readonly string[], value: string) => list.length === 0 || list.includes(value);

/** Around the words looked for, else around the passage, else the beginning. */
function excerptOf(answer: Kept, words: string): AnswerRowView['excerpt'] {
  const found = words ? answer.text.toLowerCase().indexOf(words.toLowerCase()) : -1;
  const start = found >= 0 ? found : answer.start;
  const end = found >= 0 ? found + words.length : answer.end;
  if (start < 0) return { before: answer.text.slice(0, 180), marked: '', after: '' };
  const line = (part: string) => part.replaceAll('\n\n', ' ');
  return { before: line(answer.text.slice(0, start)), marked: line(answer.text.slice(start, end)), after: line(answer.text.slice(end)) };
}

const ranks: readonly (Tone | null)[] = ['negative', 'mixed', 'neutral', 'positive', null];

/** A page of the answers a query asks for. The cursor is the number of answers before it. */
export function answersOf(prompts: readonly PromptView[], query: URLSearchParams, now: number): Answer {
  const words = query.get('text') ?? '';
  const from = now - (Number(query.get('days') ?? 30) - 1) * day;
  const branded = query.get('branded');
  const found = every(prompts, now).filter(
    (answer) =>
      Date.parse(answer.askedAt) >= from - (from % day) &&
      holds(listOf(query.get('engines')), answer.route) &&
      holds(listOf(query.get('countries')), answer.country) &&
      holds(listOf(query.get('intents')), answer.intent ?? '') &&
      (listOf(query.get('tags')).length === 0 || listOf(query.get('tags')).some((tag) => answer.tags.includes(tag))) &&
      (branded === null || String(answer.branded) === branded) &&
      (query.get('told') === null || query.get('told') === answer.told) &&
      (query.get('tone') === null || query.get('tone') === answer.way.tone) &&
      answer.text.toLowerCase().includes(words.toLowerCase()),
  );
  if (query.get('order') === 'least_positive') found.sort((one, other) => ranks.indexOf(one.way.tone) - ranks.indexOf(other.way.tone));
  const start = Number(query.get('cursor') || 0);
  const limit = Number(query.get('limit') ?? 25);
  const answers = found.slice(start, start + limit).map(
    (answer): AnswerRowView => ({
      id: answer.id,
      promptId: answer.promptId,
      prompt: answer.prompt,
      plugin: answer.plugin,
      route: answer.route,
      country: answer.country,
      language: answer.language,
      askedAt: answer.askedAt,
      told: answer.told,
      recommended: answer.way.recommended,
      tone: answer.way.tone,
      position: answer.way.place,
      excerpt: excerptOf(answer, words),
    }),
  );
  const next = start + limit < found.length ? String(start + limit) : null;
  return { status: 200, value: { answers, next } satisfies AnswersView };
}

/** Up to two passages of each tone, at most one from a prompt, as the judge was surest of them. */
export function quotesOf(prompts: readonly PromptView[], now: number): QuoteView[] {
  const kept = every(prompts, now);
  return (['positive', 'neutral', 'mixed', 'negative'] as const).flatMap((tone) => {
    const own = new Map(kept.filter((answer) => answer.way.tone === tone).map((answer) => [answer.promptId, answer]));
    return [...own.values()].slice(0, 2).map((answer) => ({ answerId: answer.id, promptId: answer.promptId, prompt: answer.prompt, route: answer.route, askedAt: answer.askedAt, tone, excerpt: excerptOf(answer, '') }));
  });
}

/** The passages that several answers share, the most frequent first, with one wording each. */
export function statementsOf(prompts: readonly PromptView[], now: number): StatementsView {
  const groups = new Map<string, ReturnType<typeof every>>();
  for (const answer of every(prompts, now)) {
    if (answer.way.told !== 'named' || !answer.way.tone) continue;
    const said = excerptOf(answer, '').marked;
    groups.set(said, [...(groups.get(said) ?? []), answer]);
  }
  const found = [...groups].sort(([, one], [, other]) => other.length - one.length);
  const statements = found.map(([said, own]) => {
    const [latest] = own;
    return {
      tone: latest?.way.tone ?? null,
      answers: own.length,
      prompts: new Set(own.map((answer) => answer.promptId)).size,
      routes: [...new Set(own.map((answer) => answer.route))],
      examples: latest ? [{ answerId: latest.id, prompt: latest.prompt, route: latest.route, country: latest.country, askedAt: latest.askedAt, text: said }] : [],
    };
  });
  const read = found.reduce((total, [, own]) => total + own.length, 0);
  return { statements: statements.filter((one) => one.answers > 1), read, alone: found.filter(([, own]) => own.length < 2).length };
}

/** One stored answer whole. */
export function answerOf(prompts: readonly PromptView[], id: string, now: number): Answer {
  const found = every(prompts, now).find((answer) => answer.id === id);
  if (!found) return { status: 404, value: { code: 'not_found', message: 'This project has no such answer.' } };
  const { way: _way, start: _start, end: _end, tags: _tags, intent: _intent, branded: _branded, ...whole } = found;
  return { status: 200, value: whole satisfies AnswerView };
}
