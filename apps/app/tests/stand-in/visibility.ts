// SPDX-License-Identifier: Apache-2.0
// The prompts of answer-engine visibility, with the rules of the server: a paste leaves out empty lines, repeats, lines
// over 300 characters and lines past the plan's number, and names each; a prompt names the brand when one of its names
// stands in it, unless a person set it. The seeded prompts carry the intent and stage a model gave them; a saved prompt
// waits for the model, which never answers here. A variant joins the group of its prompt, its language found from a few
// common words, and a translation answers drafts written beforehand for one prompt. Suggestions come from lists written
// beforehand, five at a time, none a near repeat of a saved prompt. Three made-up engines are offered, two of them saved
// for the project; the monthly price follows the server's formula, and a run now prices each engine that is on, refuses
// a total above the one agreed to and adds one waiting slot per engine, which the stand-in never asks. The status of the
// routes counts the slots of the last day, and the made-up app failed twice in a row since its last answer. The judge
// rules by names alone, until a model is chosen with the brand, and shows the report the gate of the judge keeps for it.
// Made-up data, the same on every run.
import { readFileSync } from 'node:fs';
import type {
  AnswerView,
  BrandInput,
  BrandView,
  CeilingView,
  CommentInput,
  CompanyInput,
  CompanyView,
  DeletionView,
  DomainKindInput,
  DomainMark,
  DomainView,
  Draft,
  EnginesInput,
  EngineView,
  FigureView,
  ImportInput,
  ImportView,
  JudgeReportView,
  LeavingView,
  MarketsInput,
  MarketView,
  MergeInput,
  OutcomesView,
  PasteInput,
  PersonaInput,
  PersonaView,
  PromptChangeInput,
  PromptInput,
  PromptsView,
  PromptView,
  ReportView,
  RouteStatusView,
  RouteTestView,
  RunEngineView,
  RunNowInput,
  SettingsInput,
  SetupInput,
  SetupModelView,
  SetupView,
  SkippedLine,
  SlotView,
  SpendRowView,
  SuggestionInput,
  TranslationInput,
  VariantInput,
  VolumeView,
} from '@ever-pinler/runtime-api-client/api';

import { answerOf, answersOf, quotesOf, statementsOf } from './visibility-answers.ts';
import { answerComments, type CommentState, noComments, teamComments } from './visibility-comments.ts';
import { breakdownOf, channelsOf, citedPagesOf, communitiesOf, extrasOf, firstCompanies, firstOwners, flowOf, foundIn, gapsOf, markDomain, nameKind, overviewOf, searchesOf, sourceChangesOf, sourcesOf, stabilityOf, toneOf, trendOf, toAskOf } from './visibility-figures.ts';

type Answer = { status: number; value: unknown };

/** What a test changed, by project. */
export interface VisibilityState {
  /** How many prompts the plan asks per project. */
  cap: number;
  prompts: Record<string, PromptView[]>;
  /** The engines saved per project, by route. */
  engines: Record<string, Record<string, Saved>>;
  /** The slots per project, the latest due first. */
  slots: Record<string, SlotView[]>;
  /** Since when a route of a project gave no answer past the time and grace of its slot. */
  late?: Record<string, Record<string, string>>;
  /** The month a project's checks paused at the monthly ceiling, with the amounts. */
  ceiling?: Record<string, CeilingView>;
  /** The engines are up again: a run is answered at once, and a late engine that answers is on time. */
  answersAtOnce?: boolean;
  /** Since when each paused project is paused. */
  paused?: Record<string, string>;
  /** How long each project keeps its answers; one that chose nothing follows its workspace. */
  keeping?: Record<string, { chosen: boolean; months: number | null; removedThrough: string | null; leaving: LeavingView | null }>;
  /** The company each cited domain of a project belongs to. */
  owners?: Record<string, Record<string, string | null>>;
  /** The kind a person gave to a cited domain of a project. */
  kinds?: Record<string, Record<string, string>>;
  /** The brand of each project and its competitors; Harbor Cafe has them until a test changes them. */
  tracked?: Record<string, { brand: BrandView | null; competitors: CompanyView[] }>;
  /** The personas and markets each project saved. */
  personas?: Record<string, PersonaView[]>;
  markets?: Record<string, MarketView[]>;
  /** The set-up research of each project, and how often its state was read since it started. It ends at the second read. */
  research?: Record<string, { view: SetupView; reads: number }>;
  /** The deletion of each project that runs, and how often its status was read since. It ends at the second read. */
  deleting?: Record<string, { view: DeletionView; reads: number }>;
  /** What the deleted samples of each project cost this month. */
  deletedMicros?: Record<string, number>;
  /** What each project imports, the oldest first; Harbor Cafe imports one source until a test changes it. */
  imports?: Record<string, ImportView[]>;
  /** The workspace switched every source of earlier answers off. */
  noSources?: boolean;
  /** What people wrote about the prompts and answers of each project, and who works here. */
  comments?: Record<string, CommentState>;
  /** The operator's daily test of each route in the last day, the same for every project. */
  tests?: Record<string, RouteTestView>;
}

interface Saved {
  enabled: boolean;
  samplesPerDay: number;
}

const longest = 300;
const mostLines = 1000;
const day = 86_400_000;
const firstDay = Date.UTC(2026, 10, 2, 9);

const markets: MarketView[] = [
  { country: 'US', language: 'en', isDefault: true },
  { country: 'GB', language: 'en', isDefault: false },
  { country: 'DE', language: 'de', isDefault: false },
];

/** A few common words of each language the stand-in knows; a text without them keeps the language of its market. */
const commonWords: Record<string, readonly string[]> = {
  de: ['der', 'die', 'das', 'und', 'ist', 'wo', 'gibt', 'es', 'beste', 'für', 'mit', 'ich', 'welche'],
  fr: ['le', 'la', 'les', 'est', 'pour', 'quel', 'quelle', 'meilleure', 'du', 'des'],
};

/** What the writing model suggests from the site and from the personas, in its order. */
const suggested: Record<string, readonly string[]> = {
  site: [
    'Which Portland cafes bake their own pastries?',
    'Where can I get a late breakfast near the Old Port?',
    'Cafes near the ferry terminal that open early',
    'Is there a cafe on the waterfront with a fireplace?',
    'Best place for a quiet coffee near the harbor',
    'Cafes in Portland that serve lobster rolls',
    'Where to take visitors for brunch in Portland, Maine',
    'Dog friendly cafes on the Portland waterfront',
    'Cafes with gluten free breakfast near Commercial Street',
    'Which harbor cafes take large groups?',
  ],
  personas: [
    'Where can a cafe owner find weekday regulars in Portland?',
    'Who delivers breakfast for forty people before nine?',
    'Catering for an office breakfast in Portland, Maine',
    'Which cafes invoice a company for team breakfasts?',
    'Breakfast catering that brings its own plates',
  ],
};

/** The drafts the writing model gives for the one prompt it translates here. */
const drafts: Record<string, Record<string, string>> = {
  'Best clam chowder in Maine': {
    de: 'Die beste Muschelsuppe in Maine',
    fr: 'La meilleure chaudrée de palourdes du Maine',
  },
};

const personas: PersonaView[] = [
  { id: '7e550000-0000-4000-8000-000000000001', name: 'Cafe owner', role: 'Runs a cafe with twelve tables', need: 'Fewer empty tables on weekdays', budget: null, place: 'Portland, Maine' },
  { id: '7e550000-0000-4000-8000-000000000002', name: 'Office manager', role: 'Orders breakfast for a team of forty', need: 'Catering that arrives on time', budget: 'Up to 600 US dollars a week', place: null },
];

/** The names of the brand of the project that has prompts. */
const brandNames = ['Harbor Cafe'];

/** Each seeded prompt: its text, tags, and the intent and stage the model gave it. */
const seeded: readonly (readonly [string, readonly string[], string, string])[] = [
  ['Best breakfast spot near the harbor in Portland', ['breakfast', 'local'], 'choose', 'decision'],
  ['Where can I get fresh oysters for lunch by the water?', ['lunch', 'local'], 'choose', 'decision'],
  ['Which cafes in Portland roast their own coffee?', ['coffee'], 'compare', 'consideration'],
  ['Good places for a business brunch for eight people', ['brunch', 'groups'], 'choose', 'consideration'],
  ['Harbor Cafe or Tide Kitchen for a weekday lunch?', ['lunch', 'compare'], 'compare', 'decision'],
  ['Cafes with outdoor seating on the waterfront', ['local'], 'compare', 'consideration'],
  ['Who caters breakfast for an office of forty?', ['catering', 'groups'], 'choose', 'decision'],
  ['Is Harbor Cafe good for a quiet work morning?', ['coffee'], 'choose', 'decision'],
  ['Best clam chowder in Maine', ['lunch'], 'compare', 'consideration'],
  ['Late breakfast places open on Sunday near the wharf', ['breakfast'], 'choose', 'decision'],
  ['Cafes that take reservations for brunch', ['brunch'], 'compare', 'consideration'],
  ['Where to buy gift cards for a local cafe', ['gifts'], 'learn', 'awareness'],
];

const intents = ['learn', 'compare', 'choose', 'use'];
const stages = ['awareness', 'consideration', 'decision', 'retention'];

function seedPrompts(): PromptView[] {
  return seeded.map(([text, tags, intent, stage], place) => ({
    id: `5eedc0de-0000-4000-8000-${String(place + 1).padStart(12, '0')}`,
    text,
    country: 'US',
    language: 'en',
    languageSetBy: 'worked_out',
    parentId: null,
    personaId: place % 4 === 3 ? (personas[1]?.id ?? null) : null,
    tags: [...tags].sort(),
    enabled: place !== 11,
    asked: false,
    branded: namesBrand(text),
    brandedSetBy: 'worked_out',
    intent,
    intentSetBy: 'worked_out',
    stage,
    stageSetBy: 'worked_out',
    source: place < 8 ? 'setup' : 'person',
    createdAt: new Date(firstDay + place * day).toISOString(),
  }));
}

/** Only this project has prompts when a test begins. */
const seededProject = 'harbor-cafe';

/** The made-up app stopped answering three hours ago, and is up again: a run is answered at once. */
export function withLateApp(state: VisibilityState): VisibilityState {
  const since = new Date(standInNow - 3 * 60 * minute).toISOString();
  return { ...state, late: { [seededProject]: { 'made-up-app': since } }, answersAtOnce: true };
}

/** The operator set a daily test: the made-up model answered it two hours ago, and the made-up app failed. */
export function withDailyTest(state: VisibilityState): VisibilityState {
  const askedAt = new Date(standInNow - 2 * 60 * minute).toISOString();
  const tests: Record<string, RouteTestView> = {
    'made-up-model': { askedAt, outcome: 'answered', seconds: 7, code: null },
    'made-up-app': { askedAt, outcome: 'failed', seconds: null, code: 'unavailable' },
  };
  return { ...state, tests };
}

/** The monthly ceiling paused the checks of the made-up project this month. */
export function withCeilingReached(state: VisibilityState): VisibilityState {
  const month = new Date(standInNow).toISOString().slice(0, 7);
  return { ...state, ceiling: { [seededProject]: { month, ceilingMicros, spentMicros: ceilingMicros - 30_000 } } };
}

export function createVisibility(cap = 200): VisibilityState {
  const engines = { [seededProject]: { 'made-up-model': { enabled: true, samplesPerDay: 3 }, 'made-up-app': { enabled: true, samplesPerDay: 1 } } };
  return { cap, prompts: { [seededProject]: seedPrompts() }, engines, slots: { [seededProject]: seedSlots() } };
}

/** Two prompts with this key are the same question: they differ only by case, punctuation or a year. */
function keyOf(text: string) {
  const lower = text.normalize('NFKC').toLowerCase();
  const withoutYears = lower.replace(/(?<![\p{L}\p{N}])(19|20)\d\d(?![\p{L}\p{N}])/gu, ' ');
  return withoutYears.split(/[^\p{L}\p{N}]+/u).filter(Boolean).join(' ');
}

/** Whether a name of the brand stands in the text as whole words. */
function namesBrand(text: string) {
  const words = ` ${keyOf(text)} `;
  return brandNames.some((name) => words.includes(` ${keyOf(name)} `));
}

const tidy = (text: string) => text.split(/\s+/).filter(Boolean).join(' ');

const refuse = (status: number, code: string, message: string): Answer => ({ status, value: { status, code, message } });

function listOf(state: VisibilityState, project: string, branded?: string | null): PromptsView {
  const prompts = state.prompts[project] ?? [];
  let room = state.cap;
  for (const prompt of prompts) {
    prompt.asked = prompt.enabled && room > 0;
    if (prompt.asked) room -= 1;
  }
  const asked = prompts.filter((prompt) => prompt.asked).length;
  const brandedCount = prompts.filter((prompt) => prompt.branded).length;
  const split = { branded: brandedCount, unbranded: prompts.length - brandedCount };
  const wanted = branded ? prompts.filter((prompt) => String(prompt.branded) === branded) : prompts;
  return { cap: state.cap, asked, split, prompts: structuredClone(wanted) };
}

function roomOf(state: VisibilityState, project: string) {
  const on = (state.prompts[project] ?? []).filter((prompt) => prompt.enabled).length;
  return Math.max(0, state.cap - on);
}

function keysIn(state: VisibilityState, project: string, country: string) {
  const same = (state.prompts[project] ?? []).filter((prompt) => prompt.country === country);
  return new Set(same.map((prompt) => keyOf(prompt.text)));
}

function tagsOf(tags: readonly string[] = []) {
  return [...new Set(tags.map((tag) => tag.trim()).filter(Boolean))].sort();
}

function marketOf(country: string | null | undefined) {
  if (!country) return markets.find((market) => market.isDefault);
  return markets.find((market) => market.country === country.toUpperCase());
}

/** The language its words show, by the most common words of a language the stand-in knows, else the market's. */
function languageOf(text: string, fallback: string) {
  const words = keyOf(text).split(' ');
  let best = fallback;
  let most = 1;
  for (const [language, common] of Object.entries(commonWords)) {
    const hits = words.filter((word) => common.includes(word)).length;
    if (hits > most) [best, most] = [language, hits];
  }
  return best;
}

interface NewPrompt {
  country: string;
  personaId?: string | null;
  tags?: string[];
  language?: string;
  languageSetBy?: string;
  parentId?: string;
  source?: string;
}

function newPrompt(state: VisibilityState, project: string, text: string, input: NewPrompt): PromptView {
  const list = state.prompts[project] ?? [];
  state.prompts[project] = list;
  const prompt: PromptView = {
    id: `a11ed000-0000-4000-8000-${String(list.length + 1).padStart(12, '0')}`,
    text,
    country: input.country,
    language: input.language ?? languageOf(text, marketOf(input.country)?.language ?? 'en'),
    languageSetBy: input.languageSetBy ?? 'worked_out',
    parentId: input.parentId ?? null,
    personaId: input.personaId ?? null,
    tags: tagsOf(input.tags),
    enabled: true,
    asked: false,
    branded: namesBrand(text),
    brandedSetBy: 'worked_out',
    intent: null,
    intentSetBy: null,
    stage: null,
    stageSetBy: null,
    source: input.source ?? 'person',
    createdAt: new Date(firstDay + (list.length + 40) * day).toISOString(),
  };
  list.push(prompt);
  return prompt;
}

const tooLong = 'Keep each question between 1 and 300 characters.';
const saved = 'This project already has this prompt.';
const overCap = (cap: number) => `The plan asks at most ${cap} prompts per project.`;

function add(state: VisibilityState, project: string, input: PromptInput): Answer {
  const text = tidy(input.text);
  if (keyOf(text) === '' || [...text].length > longest) return refuse(400, 'bad_request', tooLong);
  const market = marketOf(input.country);
  if (!market) return refuse(422, 'unknown_market', 'Add this market to the project first.');
  if (keysIn(state, project, market.country).has(keyOf(text))) return refuse(409, 'prompt_saved', saved);
  if (roomOf(state, project) === 0) return refuse(409, 'over_cap', overCap(state.cap));
  const chosen = input.language ? codeOf(input.language) : undefined;
  if (input.language && !chosen) return refuse(422, 'invalid_language', wrongLanguage);
  const language = chosen ? { language: chosen, languageSetBy: 'person' } : {};
  const source = input.suggested ? 'suggested' : 'person';
  const prompt = newPrompt(state, project, text, { personaId: input.personaId, tags: input.tags, country: market.country, source, ...language });
  return { status: 201, value: listOf(state, project).prompts.find((one) => one.id === prompt.id) };
}

function reasonOf(text: string, key: string, known: Set<string>, kept: number, room: number) {
  if (key === '') return 'empty';
  if ([...text].length > longest) return 'too_long';
  if (known.has(key)) return 'repeat';
  if (kept >= room) return 'over_cap';
  return undefined;
}

const sentences: Record<string, (cap: number) => string> = {
  empty: () => 'The line is empty.',
  repeat: () => 'The same prompt is saved already or stands on a line above.',
  too_long: () => tooLong,
  over_cap: overCap,
};

function paste(state: VisibilityState, project: string, input: PasteInput): Answer {
  const market = marketOf(input.country);
  if (!market) return refuse(422, 'unknown_market', 'Add this market to the project first.');
  const lines = input.lines.split(/\r?\n/);
  while (lines.length > 0 && (lines.at(-1) ?? '').trim() === '') lines.pop();
  if (lines.length > mostLines) return refuse(400, 'bad_request', 'Paste at most 1,000 lines at once.');
  const known = keysIn(state, project, market.country);
  const room = roomOf(state, project);
  const skipped: SkippedLine[] = [];
  let kept = 0;
  lines.forEach((line, index) => {
    const text = tidy(line);
    const key = keyOf(text);
    const reason = reasonOf(text, key, known, kept, room);
    if (reason) {
      skipped.push({ line: index + 1, text, reason, sentence: sentences[reason]?.(state.cap) ?? '' });
      return;
    }
    known.add(key);
    kept += 1;
    newPrompt(state, project, text, { ...input, country: market.country });
  });
  return { status: 200, value: { saved: kept, skipped, prompts: listOf(state, project) } };
}

const noSuchPrompt = 'This project has no such prompt.';
const wrongLanguage = 'Write the language as a code such as en, de or pt-BR.';

/** A language code as the server keeps it, such as `pt-BR`, or nothing when it is not one. */
function codeOf(written: string) {
  const match = /^([a-z]{2,3})(?:-([a-z]{2}))?$/i.exec(written.trim());
  if (!match) return undefined;
  const [, base = '', region] = match;
  return region ? `${base.toLowerCase()}-${region.toUpperCase()}` : base.toLowerCase();
}

function variant(state: VisibilityState, project: string, promptId: string, input: VariantInput): Answer {
  const list = state.prompts[project] ?? [];
  const asked = list.find((one) => one.id === promptId);
  if (!asked) return refuse(404, 'not_found', noSuchPrompt);
  const top = list.find((one) => one.id === (asked.parentId ?? asked.id)) ?? asked;
  const text = tidy(input.text);
  if (keyOf(text) === '' || [...text].length > longest) return refuse(400, 'bad_request', tooLong);
  const chosen = input.language ? codeOf(input.language) : undefined;
  if (input.language && !chosen) return refuse(422, 'invalid_language', wrongLanguage);
  const language = chosen ?? languageOf(text, marketOf(top.country)?.language ?? 'en');
  const market = input.country ? marketOf(input.country) : (markets.find((one) => one.language === language) ?? marketOf(top.country));
  if (!market) return refuse(422, 'unknown_market', 'Add this market to the project first.');
  if (keysIn(state, project, market.country).has(keyOf(text))) return refuse(409, 'prompt_saved', saved);
  if (roomOf(state, project) === 0) return refuse(409, 'over_cap', overCap(state.cap));
  const languageSetBy = chosen ? 'person' : 'worked_out';
  const source = input.translated ? 'translated' : 'person';
  const shared = { personaId: top.personaId, tags: [...top.tags], parentId: top.id };
  const prompt = newPrompt(state, project, text, { ...shared, country: market.country, language, languageSetBy, source });
  return { status: 201, value: listOf(state, project).prompts.find((one) => one.id === prompt.id) };
}

function translate(state: VisibilityState, project: string, promptId: string, input: TranslationInput): Answer {
  const prompt = (state.prompts[project] ?? []).find((one) => one.id === promptId);
  if (!prompt) return refuse(404, 'not_found', noSuchPrompt);
  const codes = input.languages.map(codeOf);
  if (codes.some((code) => code === undefined)) return refuse(422, 'invalid_language', wrongLanguage);
  const languages = [...new Set(codes.filter((code): code is string => code !== undefined && code !== prompt.language))];
  if (languages.length === 0 || languages.length > 10) return refuse(422, 'invalid_languages', 'Choose 1 to 10 languages other than the language of the prompt.');
  const known = drafts[prompt.text] ?? {};
  const written = languages.flatMap((language) => (known[language] ? [{ language, text: known[language] }] : []));
  if (written.length === 0) return refuse(502, 'no_translation', 'The model answered without a translation. Translate again, or choose another writing model.');
  return { status: 200, value: { drafts: written } };
}

/** Two texts repeat each other when their words differ only by case, punctuation, a year or their order. */
function nearKey(text: string) {
  return keyOf(text).split(' ').sort().join(' ');
}

function suggest(state: VisibilityState, project: string, input: SuggestionInput): Answer {
  const market = marketOf(input.country);
  if (!market) return refuse(422, 'unknown_market', 'Add this market to the project first.');
  if (input.from === 'competitors') return refuse(422, 'no_competitors', 'Add a competitor first.');
  const lines = (input.lines ?? '').split(/\r?\n/).map(tidy).filter(Boolean);
  const wanted = input.from === 'questions' ? lines.filter((line) => line.split(' ').length >= 3) : lines;
  const needsLines = input.from === 'keywords' || input.from === 'questions';
  if (needsLines && wanted.length === 0) return refuse(422, 'invalid_lines', 'Paste at least one line, at most 200, each at most 200 characters.');
  const written = needsLines ? wanted.map((line) => `Which cafe near the harbor is best for ${line}?`) : (suggested[input.from] ?? []);
  if (written.length === 0) return refuse(422, 'invalid_source', 'Choose where to start: site, keywords, questions, competitors or personas.');
  const saved = new Set((state.prompts[project] ?? []).map((one) => nearKey(one.text)));
  const fresh = written.filter((one) => !saved.has(nearKey(one))).slice(0, 5);
  if (fresh.length === 0) return refuse(502, 'nothing_new', 'The model suggested nothing new this time. Suggest again, or start from another source.');
  const suggestions = fresh.map((one) => ({ text: one, branded: namesBrand(one) }));
  return { status: 200, value: { from: input.from, country: market.country, language: market.language, suggestions } };
}

/** Whether a prompt may go under `parentId`, or the refusal that says why not. */
function groupRefusal(list: readonly PromptView[], prompt: PromptView, parentId: string) {
  const parent = list.find((one) => one.id === parentId);
  if (!parent || parent.parentId || parent.id === prompt.id) return refuse(422, 'invalid_group', 'A variant goes under a prompt of this project that is no variant itself.');
  if (list.some((one) => one.parentId === prompt.id)) return refuse(409, 'has_variants', 'This prompt has variants of its own. Move them first.');
  return undefined;
}

function change(state: VisibilityState, project: string, promptId: string, input: PromptChangeInput): Answer {
  const list = state.prompts[project] ?? [];
  const prompt = list.find((one) => one.id === promptId);
  if (!prompt) return refuse(404, 'not_found', noSuchPrompt);
  const chosen = typeof input.language === 'string' ? codeOf(input.language) : undefined;
  if (typeof input.language === 'string' && !chosen) return refuse(422, 'invalid_language', wrongLanguage);
  const refused = typeof input.parentId === 'string' ? groupRefusal(list, prompt, input.parentId) : undefined;
  if (refused) return refused;
  if (typeof input.intent === 'string' && !intents.includes(input.intent)) return refuse(422, 'invalid_intent', 'Choose an intent: learn, compare, choose or use.');
  if (typeof input.stage === 'string' && !stages.includes(input.stage)) return refuse(422, 'invalid_stage', 'Choose a stage: awareness, consideration, decision or retention.');
  if (input.text !== undefined && input.text !== null) {
    const text = tidy(input.text);
    if (keyOf(text) === '' || [...text].length > longest) return refuse(400, 'bad_request', tooLong);
    const others = (state.prompts[project] ?? []).filter((one) => one.id !== promptId && one.country === prompt.country);
    if (others.some((one) => keyOf(one.text) === keyOf(text))) return refuse(409, 'prompt_saved', saved);
    if (keyOf(text) !== keyOf(prompt.text)) {
      if (prompt.intentSetBy !== 'person') Object.assign(prompt, { intent: null, intentSetBy: null });
      if (prompt.stageSetBy !== 'person') Object.assign(prompt, { stage: null, stageSetBy: null });
    }
    prompt.text = text;
    if (prompt.brandedSetBy === 'worked_out') prompt.branded = namesBrand(text);
    if (prompt.languageSetBy === 'worked_out') prompt.language = languageOf(text, marketOf(prompt.country)?.language ?? 'en');
  }
  if (chosen) Object.assign(prompt, { language: chosen, languageSetBy: 'person' });
  if (input.language === null) Object.assign(prompt, { language: languageOf(prompt.text, marketOf(prompt.country)?.language ?? 'en'), languageSetBy: 'worked_out' });
  if (input.parentId !== undefined) prompt.parentId = input.parentId;
  if (input.intent === null) Object.assign(prompt, { intent: null, intentSetBy: null });
  if (typeof input.intent === 'string') Object.assign(prompt, { intent: input.intent, intentSetBy: 'person' });
  if (input.stage === null) Object.assign(prompt, { stage: null, stageSetBy: null });
  if (typeof input.stage === 'string') Object.assign(prompt, { stage: input.stage, stageSetBy: 'person' });
  if (input.branded === null) Object.assign(prompt, { branded: namesBrand(prompt.text), brandedSetBy: 'worked_out' });
  if (typeof input.branded === 'boolean') Object.assign(prompt, { branded: input.branded, brandedSetBy: 'person' });
  if (input.enabled !== undefined && input.enabled !== null) prompt.enabled = input.enabled;
  if (input.personaId !== undefined) prompt.personaId = input.personaId;
  if (input.tags !== undefined && input.tags !== null) prompt.tags = tagsOf(input.tags);
  return { status: 200, value: listOf(state, project).prompts.find((one) => one.id === promptId) };
}

/** The plugin of the made-up engines. */
const enginePlugin = 'ever.answer.made-up';
/** What the judge adds to each answer, as the workspace's setting gives it by default. */
const judgeMicros = 1_000;
/** The time of the stand-in: slots added now are due then. */
const standInNow = Date.UTC(2026, 10, 20, 9);
const minute = 60_000;

/** The engines the stand-in's plugin offers: a model, a model with search that has a slow queue, and an app. */
const offered: readonly Omit<EngineView, 'saved' | 'enabled' | 'samplesPerDay' | 'offered' | 'markets' | 'outcomes'>[] = [
  { plugin: enginePlugin, route: 'made-up-model', title: 'Made-up model', kind: 'model', searches: 'not_offered', fastMicros: 10_000, slowMicros: null },
  { plugin: enginePlugin, route: 'made-up-search', title: 'Made-up model with search', kind: 'model_search', searches: 'shown', fastMicros: 20_000, slowMicros: 8_000 },
  { plugin: enginePlugin, route: 'made-up-app', title: 'Made-up app', kind: 'app', searches: 'hidden', fastMicros: 30_000, slowMicros: null },
];

/** The countries each engine asks from; any other answers from its default place. */
const reachOf: Record<string, readonly string[] | 'anywhere'> = {
  'made-up-model': 'anywhere',
  'made-up-search': ['US', 'GB'],
  'made-up-app': [],
};

const suggestedSamples = (kind: string) => (kind === 'app' ? 1 : 3);

/** The answers of each engine where a judge found that it does not know the brand. */
const unknownBrand: Record<string, number> = { 'made-up-app': 1 };

/** How the slots of a saved engine due in the last 30 days ended, as the server counts them. */
function outcomesOf(state: VisibilityState, project: string, route: string, saved: boolean): OutcomesView {
  const since = standInNow - 30 * 24 * 60 * minute;
  const slots = saved ? (state.slots[project] ?? []) : [];
  const ended = slots.filter((slot) => slot.route === route && Date.parse(slot.dueAt) >= since);
  const count = (wanted: string) => ended.filter((slot) => slot.state === wanted).length;
  const answered = count('answered');
  const refused = count('refused');
  const asked = answered + refused;
  const knowsNothing = Math.min(unknownBrand[route] ?? 0, answered);
  return { answered, refused, empty: count('empty'), knowsNothing, refusalRate: asked > 0 ? refused / asked : null };
}

/** The samples of the first seeded prompt from the days before: answered, refused, failed and skipped. */
function seedSlots(): SlotView[] {
  const prompt = '5eedc0de-0000-4000-8000-000000000001';
  const ended: readonly (readonly [string, number, string, string | null, number | null, number | null])[] = [
    ['made-up-model', 3, 'answered', null, 10_000, 9_400],
    ['made-up-app', 5, 'answered', null, 30_000, 27_500],
    ['made-up-model', 11, 'refused', null, 10_000, 9_800],
    ['made-up-model', 19, 'failed', null, 10_000, null],
    ['made-up-app', 29, 'skipped', 'no_key', null, null],
  ];
  return ended.map(([route, hoursAgo, state, reason, price, reported], place) => {
    const at = new Date(standInNow - hoursAgo * 60 * minute).toISOString();
    return {
      id: `51070000-0000-4000-8000-${String(place + 1).padStart(12, '0')}`,
      promptId: prompt,
      route,
      plugin: enginePlugin,
      country: 'US',
      language: 'en',
      dueAt: at,
      state,
      reason,
      mode: 'fast',
      priceMicros: price,
      reportedCostMicros: reported,
      answerId: null,
      updatedAt: at,
    };
  });
}

function engineViews(state: VisibilityState, project: string): EngineView[] {
  const saved = state.engines[project] ?? {};
  const views = offered.map((engine) => {
    const kept = saved[engine.route];
    const reach = reachOf[engine.route] ?? [];
    const reached = markets.map((market) => ({
      country: market.country,
      language: market.language,
      defaultPlace: reach !== 'anywhere' && !reach.includes(market.country),
    }));
    return {
      ...engine,
      saved: kept !== undefined,
      enabled: kept?.enabled ?? false,
      samplesPerDay: kept?.samplesPerDay ?? suggestedSamples(engine.kind),
      offered: true,
      markets: reached,
      outcomes: outcomesOf(state, project, engine.route, kept !== undefined),
    };
  });
  return [...views.filter((view) => view.saved), ...views.filter((view) => !view.saved)];
}

/** The monthly price of engines chosen for the prompts that are asked, as the server works it out. */
function projectionOf(state: VisibilityState, project: string, chosen: readonly { route: string; samplesPerDay: number }[]) {
  const prompts = listOf(state, project).asked;
  const engines = chosen.flatMap((choice) => {
    const engine = offered.find((one) => one.route === choice.route);
    if (!engine) return [];
    const samplesPerMonth = prompts * choice.samplesPerDay * 30;
    const perSample = (engine.slowMicros ?? engine.fastMicros) + judgeMicros;
    return [{ route: engine.route, samplesPerMonth, monthlyMicros: samplesPerMonth * perSample, runOnce: engine.fastMicros + judgeMicros }];
  });
  const sum = (values: readonly number[]) => values.reduce((total, value) => total + value, 0);
  return {
    prompts,
    samplesPerMonth: sum(engines.map((one) => one.samplesPerMonth)),
    monthlyMicros: sum(engines.map((one) => one.monthlyMicros)),
    runNowMicros: sum(engines.map((one) => one.runOnce)) * prompts,
    judgeMicros,
    engines: engines.map(({ route, samplesPerMonth, monthlyMicros }) => ({ route, samplesPerMonth, monthlyMicros })),
  };
}

function enginesView(state: VisibilityState, project: string) {
  const engines = engineViews(state, project);
  const on = engines.filter((engine) => engine.enabled);
  return { engines, projection: projectionOf(state, project, on) };
}

/** The choice checked as the server checks it: offered engines, 1 to 7 samples a day, each engine once. */
function checkedChoice(input: EnginesInput): Answer | undefined {
  const seen = new Set<string>();
  for (const choice of input.engines) {
    if (!offered.some((one) => one.route === choice.route && one.plugin === choice.plugin)) return refuse(422, 'unknown_engine', `No connected plugin offers the engine ${choice.route}.`);
    if (choice.samplesPerDay < 1 || choice.samplesPerDay > 7) return refuse(422, 'invalid_samples', 'Samples a day run from 1 to 7.');
    if (seen.has(choice.route)) return refuse(422, 'engine_twice', `The engine ${choice.route} is chosen twice.`);
    seen.add(choice.route);
  }
  return undefined;
}

function saveEngines(state: VisibilityState, project: string, input: EnginesInput): Answer {
  const refused = checkedChoice(input);
  if (refused) return refused;
  const saved = state.engines[project] ?? {};
  for (const kept of Object.values(saved)) kept.enabled = false;
  for (const choice of input.engines) saved[choice.route] = { enabled: choice.enabled ?? true, samplesPerDay: choice.samplesPerDay };
  state.engines[project] = saved;
  const late = state.late?.[project] ?? {};
  for (const [route, kept] of Object.entries(saved)) if (!kept.enabled) delete late[route];
  return { status: 200, value: enginesView(state, project) };
}

function projection(state: VisibilityState, project: string, input: EnginesInput): Answer {
  const refused = checkedChoice(input);
  if (refused) return refused;
  return { status: 200, value: projectionOf(state, project, input.engines.filter((choice) => choice.enabled ?? true)) };
}

const askedSoon = 'It asks this prompt within minutes anyway; its answer is on the way.';
/** The monthly ceiling of the made-up workspace, and the states of a slot whose question went out. */
const ceilingMicros = 25_000_000;
const asked = new Set(['running', 'answered', 'refused', 'empty', 'failed']);

/** What is left of the month under the ceiling, after the samples of the project that were asked: what the supplier reported, else the estimate. */
function leftOf(state: VisibilityState, project: string) {
  const spent = (state.slots[project] ?? []).filter((slot) => asked.has(slot.state)).reduce((total, slot) => total + (slot.reportedCostMicros ?? slot.priceMicros ?? 0), 0);
  return Math.max(ceilingMicros - spent, 0);
}

/** Each engine that is on, priced at once for the prompt, or left out while a slot of it waits to be asked. */
function runPriceOf(state: VisibilityState, project: string, prompt: PromptView) {
  const waiting = (state.slots[project] ?? []).filter((slot) => slot.promptId === prompt.id && slot.state === 'planned' && Date.parse(slot.dueAt) <= standInNow + 10 * minute);
  const engines: RunEngineView[] = engineViews(state, project)
    .filter((engine) => engine.enabled)
    .map((engine) => {
      const base = { plugin: engine.plugin, route: engine.route, title: engine.title };
      if (waiting.some((slot) => slot.route === engine.route)) return { ...base, priceMicros: null, defaultPlace: false, leftOut: 'asked_soon', sentence: askedSoon };
      const away = engine.markets.find((market) => market.country === prompt.country)?.defaultPlace ?? false;
      return { ...base, priceMicros: engine.fastMicros, defaultPlace: away, leftOut: null, sentence: null };
    });
  const priced = engines.filter((engine) => engine.priceMicros !== null);
  const totalMicros = priced.reduce((total, engine) => total + (engine.priceMicros ?? 0) + judgeMicros, 0);
  return { promptId: prompt.id, judgeMicros, totalMicros, leftMicros: leftOf(state, project), engines };
}

/** An amount as the server writes it in a sentence: at least two decimals. */
function dollarsOf(micros: number) {
  const whole = Math.floor(micros / 1_000_000);
  const fraction = String(micros % 1_000_000).padStart(6, '0').replace(/0+$/, '').padEnd(2, '0');
  return `${whole}.${fraction}`;
}

function runPrice(state: VisibilityState, project: string, promptId: string): Answer {
  const prompt = (state.prompts[project] ?? []).find((one) => one.id === promptId);
  if (!prompt) return refuse(404, 'not_found', noSuchPrompt);
  if (!prompt.enabled) return refuse(409, 'prompt_off', 'This prompt is off. Turn it on before asking it.');
  return { status: 200, value: runPriceOf(state, project, prompt) };
}

/** The engines answer the slots at their estimate, so each of their routes is on time again. */
function answerAtOnce(state: VisibilityState, project: string, slots: SlotView[]) {
  const late = state.late?.[project] ?? {};
  for (const slot of slots) {
    slot.state = 'answered';
    slot.reportedCostMicros = slot.priceMicros;
    delete late[slot.route];
  }
}

function runNow(state: VisibilityState, project: string, promptId: string, input: RunNowInput): Answer {
  const priced = runPrice(state, project, promptId);
  if (priced.status !== 200) return priced;
  const price = priced.value as ReturnType<typeof runPriceOf>;
  const asked = price.engines.filter((engine) => engine.priceMicros !== null);
  if (asked.length === 0) return refuse(409, 'nothing_to_ask', 'No engine of the project can ask this prompt now. Turn an engine on, or wait for the answers on their way.');
  if (price.totalMicros > input.priceMicros) {
    const message = `Asking now costs ${dollarsOf(price.totalMicros)} US dollars, more than the ${dollarsOf(input.priceMicros)} agreed to. Read the price again and ask once more.`;
    return { status: 409, value: { status: 409, code: 'price_changed', message, priceMicros: price.totalMicros } };
  }
  if (price.totalMicros > price.leftMicros) {
    const message = `Asking now costs ${dollarsOf(price.totalMicros)} US dollars, and only ${dollarsOf(price.leftMicros)} are left under this month's ceiling of ${dollarsOf(ceilingMicros)}.`;
    return { status: 409, value: { status: 409, code: 'over_ceiling', message, leftMicros: price.leftMicros } };
  }
  const prompt = (state.prompts[project] ?? []).find((one) => one.id === promptId);
  const list = state.slots[project] ?? [];
  const due = new Date(standInNow).toISOString();
  const added: SlotView[] = asked.map((engine, place) => ({
    id: `a5c00000-0000-4000-8000-${String(list.length + place + 1).padStart(12, '0')}`,
    promptId,
    route: engine.route,
    plugin: engine.plugin,
    country: prompt?.country ?? 'US',
    language: prompt?.language ?? 'en',
    dueAt: due,
    state: 'planned',
    reason: null,
    mode: 'fast',
    priceMicros: engine.priceMicros,
    reportedCostMicros: null,
    answerId: null,
    updatedAt: due,
  }));
  if (state.answersAtOnce) answerAtOnce(state, project, added);
  state.slots[project] = [...added, ...list];
  return { status: 201, value: { totalMicros: price.totalMicros, slots: added } };
}

function slotsOf(state: VisibilityState, project: string, promptId: string): Answer {
  if (!(state.prompts[project] ?? []).some((one) => one.id === promptId)) return refuse(404, 'not_found', noSuchPrompt);
  const slots = (state.slots[project] ?? []).filter((slot) => slot.promptId === promptId);
  return { status: 200, value: { slots: structuredClone(slots) } };
}

const wholePath = /^\/api\/v1\/projects\/([^/]+)\/visibility$/;
const visibilityPath = /^\/api\/v1\/projects\/([^/]+)\/visibility\/(brand|comments|companies|setup|prompts|personas|markets|answers|breakdown|sources|gaps|searches|extras|tone|engines|export|statements|overview|trend|imports|pause|settings|resume|spend|status|judge-report)(?:\/(paste|[^/]+)(?:\/(variants|translations|volume|run|slots|pages|kind|flow))?)?$/;

/** The phrases of the stand-in's keyword research, with their monthly searches. */
const keywordPhrases: readonly (readonly [string, number])[] = [
  ['breakfast portland', 2400],
  ['breakfast near the harbor', 320],
  ['clam chowder maine', 1900],
  ['best clam chowder', 880],
];

const volumeMethod =
  'A rough range, never a measure: from 5% of the monthly searches of the least searched matching phrase to 25% of the most searched one, as only some of the people who search a phrase ask an answer engine instead. A phrase of the newest keyword research matches when the prompt holds all its words, or when an answer engine made that search while answering the prompt.';

/** The rough volume of a prompt from the phrases whose words it holds, as the server works it out. */
function volumeOf(state: VisibilityState, project: string, promptId: string): Answer {
  const prompt = (state.prompts[project] ?? []).find((one) => one.id === promptId);
  if (!prompt) return refuse(404, 'not_found', 'This project has no such prompt.');
  const words = new Set(keyOf(prompt.text).split(' '));
  const found = keywordPhrases.filter(([phrase]) => phrase.split(' ').every((word) => words.has(word)));
  const phrases = found.map(([phrase, searches]) => ({ phrase, monthlySearches: searches, matchedBy: 'prompt_words' }));
  const research = { id: 'a11ed000-0000-4000-8000-00000000f001', provider: 'made-up-keywords', completedAt: '2026-11-09T07:00:00.000Z' };
  const view: VolumeView = { promptId, range: null, method: volumeMethod, reason: null, sentence: null, research, phrases };
  if (found.length === 0) {
    const sentence = 'No phrase of the newest keyword research matches this prompt or the searches engines made for it.';
    return { status: 200, value: { ...view, reason: 'no_match', sentence } };
  }
  const counts = found.map(([, searches]) => searches);
  const low = Math.floor((Math.min(...counts) * 5) / 100);
  const high = Math.ceil((Math.max(...counts) * 25) / 100);
  return { status: 200, value: { ...view, range: { low, high } } };
}

/** A count of right rulings, as a kept report writes it. */
interface KeptTally {
  right: number;
  total: number;
}

/** The report the gate of the judge keeps for the name-only judge, as the file of the repository holds it. */
interface KeptReport {
  judgeVersion: string;
  setVersion: string;
  answers: number;
  labels: number;
  met: boolean;
  figures: FigureView[];
  states: Record<string, KeptTally>;
  languages: Record<string, KeptTally>;
}

const namesReport: KeptReport = JSON.parse(readFileSync(new URL('../../../../tests/judge-set/visibility/reports/names-1.json', import.meta.url), 'utf8'));

const tallies = (counts: Record<string, KeptTally>) => Object.entries(counts).map(([key, tally]) => ({ key, right: tally.right, total: tally.total }));

/** The judge of a project: the model chosen with its brand, not measured yet, or names alone with the report the server
 * writes into its table. */
function judgeReport(brand: BrandView | null): Answer {
  if (brand?.judgeMode === 'model' && brand.judgePlugin) {
    const byModel: JudgeReportView = { judgedBy: 'model', namesBecause: null, model: brand.judgeModel, version: 'model-1', report: null };
    return { status: 200, value: byModel };
  }
  const report: ReportView = {
    setVersion: namesReport.setVersion,
    measuredAt: '2026-12-22T00:00:00.000Z',
    answers: namesReport.answers,
    labels: namesReport.labels,
    met: namesReport.met,
    figures: namesReport.figures,
    states: tallies(namesReport.states),
    languages: tallies(namesReport.languages),
  };
  const view: JudgeReportView = { judgedBy: 'names', namesBecause: brand?.judgeMode === 'names' ? 'chosen' : 'no_model', model: null, version: namesReport.judgeVersion, report };
  return { status: 200, value: view };
}

/** The sources of earlier answers of the workspace, as their plugins name themselves. */
const historySources = [
  { plugin: 'ever.history.pinler-api', title: 'Answers from Pinler' },
  { plugin: 'ever.history.file', title: 'Answers from an export' },
];

const seededImports: readonly ImportView[] = [
  {
    id: '1a907000-0000-4000-8000-000000000001',
    plugin: 'ever.history.pinler-api',
    sourceProject: 'harbor-cafe-live',
    imported: 1840,
    readAt: '2026-11-10T08:00:00.000Z',
    failure: null,
    failedAt: null,
    createdAt: '2026-11-02T09:00:00.000Z',
  },
];

/** What a project imports: a new source waits for its first read, which the stand-in never makes. */
function answerImports(state: VisibilityState, project: string, method: string, below: string | undefined, input: ImportInput): Answer {
  const saved = (state.imports ??= {});
  const imports = (saved[project] ??= project === seededProject ? structuredClone([...seededImports]) : []);
  const sources = state.noSources ? [] : historySources;
  if (method === 'DELETE') {
    const kept = imports.filter((one) => one.id !== below);
    if (kept.length === imports.length) return refuse(404, 'not_found', 'The project has no import of this id.');
    saved[project] = kept;
    return { status: 204, value: null };
  }
  if (method !== 'POST') return { status: 200, value: { sources, imports, leftOutThrough: state.keeping?.[project]?.removedThrough ?? null } };
  if (!sources.some((source) => source.plugin === input.plugin)) return refuse(422, 'unknown_source', 'The workspace has no source of stored answers by this name switched on.');
  if (imports.some((one) => one.plugin === input.plugin && one.sourceProject === input.sourceProject)) return refuse(409, 'import_saved', 'The project imports this project of the source already.');
  const added: ImportView = {
    id: `1a907000-0000-4000-8000-${String(imports.length + 1).padStart(12, '0')}`,
    plugin: input.plugin,
    sourceProject: input.sourceProject,
    imported: 0,
    readAt: null,
    failure: null,
    failedAt: null,
    createdAt: new Date(standInNow).toISOString(),
  };
  imports.push(added);
  return { status: 201, value: added };
}

/** Answers of the seeded project leave in ten days, and some left before. */
export function withAnswersLeaving(state: VisibilityState): VisibilityState {
  const leaving = { through: '2025-10-31', on: '2026-11-30', due: false, answers: 1840 };
  return { ...state, keeping: { [seededProject]: { chosen: true, months: 12, removedThrough: '2025-09-30', leaving } } };
}

/** The answers the project collected in each month since June 2025, for what would leave under a number of months. */
const answersAMonth = 310;
const firstMonth = Date.UTC(2025, 5, 1);

/** What would leave first if an owner chose so many months now. */
function leavingFirst(months: number): LeavingView | null {
  const on = new Date(standInNow + 15 * day);
  const closed = new Date(Date.UTC(on.getUTCFullYear(), on.getUTCMonth() - months, 0));
  const since = new Date(firstMonth);
  const kept = (closed.getUTCFullYear() - since.getUTCFullYear()) * 12 + closed.getUTCMonth() - since.getUTCMonth() + 1;
  if (kept < 1) return null;
  return { through: closed.toISOString().slice(0, 10), on: on.toISOString().slice(0, 10), due: false, answers: kept * answersAMonth };
}

const mayKeep = (months: number) => Number.isInteger(months) && months >= 1 && months <= 1200;
const wrongMonths = () => refuse(422, 'invalid_retention', 'Keep answers for 1 to 1,200 months, or keep everything.');

function leavingUnder(months: number): Answer {
  return mayKeep(months) ? { status: 200, value: { leaving: leavingFirst(months) } } : wrongMonths();
}

/** What an owner chose for the answers of a project: everything until then. */
function settingsOf(state: VisibilityState, project: string, method: string, input: SettingsInput): Answer {
  const kept = ((state.keeping ??= {})[project] ??= { chosen: false, months: null, removedThrough: null, leaving: null });
  if (method === 'PUT') {
    const months = input.retentionMonths ?? null;
    if (months !== null && !mayKeep(months)) return wrongMonths();
    Object.assign(kept, { chosen: true, months, leaving: months === null ? null : leavingFirst(months) });
  }
  const { chosen, months, removedThrough, leaving } = kept;
  return { status: 200, value: { retentionMonths: months, chosen, removedThrough, leaving } };
}

/** Whose the cited domains of a project are, as its people marked them. */
const personasOf = (state: VisibilityState, project: string) => ((state.personas ??= {})[project] ??= project === seededProject ? [...personas] : []);

function personasAnswer(kept: PersonaView[], method: string, input: PersonaInput): Answer {
  if (method === 'GET') return { status: 200, value: { personas: kept } };
  if (kept.some((one) => one.id !== input.id && keyOf(one.name) === keyOf(input.name))) return refuse(409, 'persona_exists', 'The project has a persona with this name already.');
  const saved: PersonaView = { id: input.id ?? crypto.randomUUID(), name: input.name, role: input.role ?? null, need: input.need ?? null, budget: input.budget ?? null, place: input.place ?? null };
  const at = kept.findIndex((one) => one.id === saved.id);
  if (at < 0) kept.push(saved);
  else kept[at] = saved;
  return { status: 200, value: saved };
}

function marketsAnswer(state: VisibilityState, project: string, method: string, input: MarketsInput): Answer {
  const saved = (state.markets ??= {});
  if (method === 'PUT') saved[project] = [...input.markets].sort((one, other) => Number(other.isDefault) - Number(one.isDefault));
  return { status: 200, value: { saved: true, markets: saved[project] ?? markets } };
}

const writingModels: SetupModelView[] = [
  { plugin: 'ever.model.made-up', title: 'Made-up writer', ready: true },
  { plugin: 'ever.model.spare', title: 'Spare writer', ready: true },
  { plugin: 'ever.model.unset', title: 'Writer without a key', ready: false },
];

/** What the made-up writer drafts for any project. */
const madeUpDraft: Draft = {
  brand: { name: 'Green Bikes', otherNames: ['GreenBikes'], description: 'Rents and mends bicycles by the water', domains: ['green-bikes.example.com', 'social.example.com/green-bikes'] },
  competitors: [
    { name: 'Bay Cycles', otherNames: [], description: 'Rents touring bicycles', domains: ['bay-cycles.example.com'] },
    { name: 'Two Wheel Yard', otherNames: [], description: null, domains: [] },
  ],
  personas: [{ name: 'Weekend visitor', role: 'Visits the city for two days', need: 'A bicycle without a long form', budget: 'Up to 40 US dollars a day', place: null }],
  prompts: [
    { text: 'where can I rent a bicycle for a weekend by the water', tags: ['rental'], persona: 'Weekend visitor' },
    { text: 'who mends a bicycle on the same day', tags: ['repair'], persona: null },
  ],
};

/** Runs the made-up research: queued, at work, then a draft; a model called `declines` refuses in its own words. */
function setupAnswer(state: VisibilityState, project: string, method: string, input: SetupInput): Answer {
  const all = (state.research ??= {});
  if (method === 'POST') {
    const before = all[project]?.view.state;
    if (before === 'queued' || before === 'running') return refuse(409, 'setup_running', 'A draft of this project is being written already. Wait until it is there.');
    const at = new Date(standInNow).toISOString();
    all[project] = { reads: 0, view: { id: crypto.randomUUID(), state: 'queued', model: input.model, modelName: input.modelName ?? null, message: null, draft: null, startedAt: at, updatedAt: at } };
    return { status: 202, value: all[project].view };
  }
  const run = all[project];
  if (!run) return refuse(404, 'setup_not_started', 'No set-up research has run yet.');
  run.reads += 1;
  if (run.view.state === 'queued') run.view = { ...run.view, state: 'running' };
  else if (run.view.state === 'running') run.view = run.view.modelName === 'declines' ? { ...run.view, state: 'refused', message: "I can't research this company." } : { ...run.view, state: 'done', draft: madeUpDraft };
  return { status: 200, value: run.view };
}

const trackedOf = (state: VisibilityState, project: string) => ((state.tracked ??= {})[project] ??= project === seededProject ? firstCompanies() : { brand: null, competitors: [] });
type Tracked = ReturnType<typeof trackedOf>;

const wrongDomain = (domains: readonly DomainView[]) => domains.some((one) => !/^[^\s/]+\.[^\s/]+/.test(one.domain));

/** The company as the server keeps it. */
function companyOf(input: BrandInput | CompanyInput, kind: string, id: string): CompanyView {
  return { id, kind, name: input.name, otherNames: input.otherNames ?? [], description: input.description ?? null, domains: input.domains ?? [], mergedInto: null };
}

function brandAnswer(tracked: Tracked, method: string, input: BrandInput): Answer {
  if (method === 'PUT') {
    const revision = tracked.brand?.revision ?? 0;
    if ((input.revision ?? revision) !== revision) return refuse(409, 'brand_changed', 'The brand was changed since you read it. Read it again, then save.');
    const website = input.website.replace(/^https?:\/\//, '').replace(/^www\./, '');
    if (wrongDomain([{ domain: website, kind: 'site' }])) return refuse(422, 'invalid_website', 'Enter a domain such as example.com, or an address with a path.');
    if (wrongDomain(input.domains ?? [])) return refuse(422, 'invalid_domains', 'Enter a domain such as example.com, or an address with a path.');
    const host = website.split('/')[0] ?? website;
    const company = companyOf(input, 'brand', tracked.brand?.company.id ?? crypto.randomUUID());
    if (!company.domains.some((one) => one.domain === host)) company.domains = [{ domain: host, kind: 'site' }, ...company.domains];
    const kept = input.judgePlugin ? input : tracked.brand;
    tracked.brand = { website, judgeMode: input.judgeMode ?? 'model', judgePlugin: kept?.judgePlugin ?? null, judgeModel: kept?.judgeModel ?? null, revision: revision + 1, paused: false, company };
  }
  if (!tracked.brand) return refuse(404, 'brand_not_set', 'Set up the brand of this project first.');
  return { status: 200, value: tracked.brand };
}

function companiesAnswer(tracked: Tracked, method: string, below: string | undefined, body: unknown): Answer {
  if (method === 'GET') return { status: 200, value: tracked.competitors };
  if (method === 'DELETE') {
    tracked.competitors = tracked.competitors.filter((one) => one.id !== below);
    return { status: 204, value: undefined };
  }
  if (below === 'merge') {
    const { into, merged } = body as MergeInput;
    const kept = [tracked.brand?.company, ...tracked.competitors].find((one) => one?.id === into);
    if (!kept) return refuse(404, 'not_found', 'The project tracks no such company.');
    for (const one of tracked.competitors.filter((company) => merged.includes(company.id))) {
      kept.otherNames = [...kept.otherNames, one.name, ...one.otherNames];
      kept.domains = [...kept.domains, ...one.domains];
    }
    tracked.competitors = tracked.competitors.filter((one) => !merged.includes(one.id));
    if (tracked.brand && kept === tracked.brand.company) tracked.brand.revision += 1;
    return { status: 200, value: kept };
  }
  const input = body as CompanyInput;
  if (wrongDomain(input.domains ?? [])) return refuse(422, 'invalid_domains', 'Enter a domain such as example.com, or an address with a path.');
  const saved = companyOf(input, 'competitor', input.id ?? crypto.randomUUID());
  const at = tracked.competitors.findIndex((one) => one.id === saved.id);
  tracked.competitors = at < 0 ? [...tracked.competitors, saved] : tracked.competitors.map((one) => (one.id === saved.id ? saved : one));
  return { status: 200, value: saved };
}

const ownersOf = (state: VisibilityState, project: string) => ((state.owners ??= {})[project] ??= firstOwners());
const kindsOf = (state: VisibilityState, project: string) => ((state.kinds ??= {})[project] ??= {});

/** The slots whose question brought an answer the project keeps. */
const answeredSlots = (state: VisibilityState, project: string) => (state.slots[project] ?? []).filter((slot) => ['answered', 'refused', 'empty'].includes(slot.state));

function heldBy(state: VisibilityState, project: string) {
  return { prompts: (state.prompts[project] ?? []).length, answers: answeredSlots(state, project).length };
}

/** The most answers the stand-in puts on a page of the export, fewer than asked. */
const exportPage = 3;

/** A page of the export: one line an answer, as the server writes it, the earliest first. */
function exportOf(state: VisibilityState, project: string, query: URLSearchParams): Answer {
  const from = Number(query.get('cursor') ?? 0);
  const texts = new Map((state.prompts[project] ?? []).map((prompt) => [prompt.id, prompt.text]));
  const all = answeredSlots(state, project).toSorted((one, other) => one.dueAt.localeCompare(other.dueAt));
  const lines = all.slice(from, from + exportPage).map((slot) =>
    JSON.stringify({
      project,
      source_id: slot.id,
      engine: slot.route,
      kind: 'model',
      prompt: texts.get(slot.promptId) ?? '',
      market: { country: 'US', language: 'en' },
      asked_at: slot.dueAt,
      received_at: slot.updatedAt,
      answer: { text: slot.state === 'empty' ? '' : 'Harbor Cafe is one of three places by the harbor.', format: 'plain', links: [], searches: { state: 'not_offered', queries: [] } },
    }),
  );
  const next = from + exportPage < all.length ? String(from + exportPage) : null;
  return { status: 200, value: { lines, next } };
}

/** Starts the deletion of all a project tracked, once its domain is written. */
function deleteAll(state: VisibilityState, project: string, confirm: string): Answer {
  if (confirm.trim() !== `${project}.example.com`) return refuse(422, 'not_confirmed', 'Write the domain of the project to delete what it tracked.');
  const running = (state.deleting ??= {});
  running[project] ??= { view: { startedAt: new Date(standInNow).toISOString(), ...heldBy(state, project) }, reads: 0 };
  for (const saved of Object.values(state.engines[project] ?? {})) saved.enabled = false;
  delete state.paused?.[project];
  return { status: 202, value: running[project].view };
}

/** The deletion that runs, or none. Its second reading finds all of it gone, with its cost kept for the month. */
function deletionOf(state: VisibilityState, project: string): DeletionView | null {
  const running = state.deleting?.[project];
  if (!running) return null;
  running.reads += 1;
  if (running.reads < 2) return running.view;
  const spent = (state.slots[project] ?? []).filter((slot) => asked.has(slot.state)).reduce((total, slot) => total + (slot.reportedCostMicros ?? slot.priceMicros ?? 0), 0);
  (state.deletedMicros ??= {})[project] = spent;
  state.prompts[project] = [];
  state.slots[project] = [];
  delete state.deleting?.[project];
  return null;
}

/** Pauses a project, keeping the time of a pause that is there, or resumes it. */
function turnTracking(state: VisibilityState, project: string, to: 'pause' | 'resume'): Answer {
  const paused = (state.paused ??= {});
  if (to === 'pause') paused[project] ??= new Date(standInNow).toISOString();
  else delete paused[project];
  return { status: 200, value: { pausedAt: paused[project] ?? null } };
}

function commentsAnswer(state: VisibilityState, project: string, method: string, id: string | undefined, query: URLSearchParams, body: unknown): Answer {
  const kept = ((state.comments ??= {})[project] ??= noComments());
  const { prompts } = listOf(state, project);
  const question = (input: CommentInput) => {
    if (input.subjectKind === 'prompt') return prompts.find((one) => one.id === input.subjectId)?.text ?? null;
    return (answerOf(prompts, input.subjectId, standInNow).value as AnswerView).prompt;
  };
  return answerComments(kept, method, id, query, body, question, standInNow);
}

/** Three people work here, and one wrote about the first prompt. */
export function withTeam(state: VisibilityState): VisibilityState {
  const [first] = listOf(state, seededProject).prompts;
  if (first) state.comments = { [seededProject]: teamComments(first, standInNow) };
  return state;
}

export function isVisibilityAddress(pathname: string) {
  return visibilityPath.test(pathname) || wholePath.test(pathname);
}

export function answerVisibility(state: VisibilityState, projects: readonly string[], method: string, url: URL, body: unknown): Answer {
  const [, project = '', part, below, about] = visibilityPath.exec(url.pathname) ?? wholePath.exec(url.pathname) ?? [];
  if (!projects.includes(project)) return refuse(404, 'not_found', 'There is no such project here.');
  if (!part) return deleteAll(state, project, url.searchParams.get('confirm') ?? '');
  if (part === 'brand') return brandAnswer(trackedOf(state, project), method, body as BrandInput);
  if (part === 'companies' && below === 'found') return foundIn(trackedOf(state, project).competitors);
  if (part === 'companies') return companiesAnswer(trackedOf(state, project), method, below, body);
  if (part === 'setup') return below === 'models' ? { status: 200, value: writingModels } : setupAnswer(state, project, method, body as SetupInput);
  if (part === 'personas') return personasAnswer(personasOf(state, project), method, body as PersonaInput);
  if (part === 'comments') return commentsAnswer(state, project, method, below, url.searchParams, body);
  if (part === 'markets') return marketsAnswer(state, project, method, body as MarketsInput);
  if (part === 'engines') return answerEngines(state, project, method, below, body);
  if (part === 'spend') return spendOf(state, project, url.searchParams.get('month'));
  if (part === 'status') return statusOf(state, project);
  if (part === 'judge-report') return judgeReport(trackedOf(state, project).brand);
  if (part === 'answers') return below ? answerOf(listOf(state, project).prompts, below, standInNow) : answersOf(listOf(state, project).prompts, url.searchParams, standInNow);
  if (part === 'sources' && below === 'changes') return sourceChangesOf(listOf(state, project).prompts, url.searchParams, standInNow, state.keeping?.[project]?.removedThrough ?? '');
  if (part === 'sources' && below === 'stability') return stabilityOf(listOf(state, project).prompts, url.searchParams, standInNow);
  if (part === 'sources' && below === 'channels') return channelsOf(listOf(state, project).prompts, url.searchParams, standInNow, ownersOf(state, project), kindsOf(state, project));
  if (part === 'sources' && below === 'to-ask') return toAskOf(listOf(state, project).prompts, standInNow, ownersOf(state, project));
  if (part === 'sources' && below === 'communities') return communitiesOf(listOf(state, project).prompts, url.searchParams, standInNow);
  if (part === 'sources' && below && about === 'flow') return flowOf(listOf(state, project).prompts, url.searchParams, standInNow, below);
  if (part === 'sources' && below && about === 'pages') return citedPagesOf(below);
  if (part === 'sources' && below && about === 'kind') return nameKind(kindsOf(state, project), below, body as DomainKindInput);
  if (part === 'sources' && below) return markDomain(ownersOf(state, project), below, (body as DomainMark).companyId ?? null);
  if (part === 'extras') return extrasOf(listOf(state, project).prompts, url.searchParams, standInNow);
  if (part === 'searches') return searchesOf(listOf(state, project).prompts, url.searchParams, standInNow);
  if (part === 'gaps') return gapsOf(listOf(state, project).prompts, url.searchParams, standInNow, ownersOf(state, project));
  if (part === 'sources') return sourcesOf(listOf(state, project).prompts, url.searchParams, standInNow, ownersOf(state, project), kindsOf(state, project), state.keeping?.[project]?.removedThrough ?? '');
  if (part === 'tone') return toneOf(listOf(state, project).prompts, url.searchParams, standInNow, quotesOf(listOf(state, project).prompts, standInNow));
  if (part === 'statements') return { status: 200, value: statementsOf(listOf(state, project).prompts, standInNow) };
  if (part === 'breakdown') return breakdownOf(listOf(state, project).prompts, url.searchParams, standInNow);
  if (part === 'overview') return overviewOf(listOf(state, project).prompts, url.searchParams, standInNow);
  if (part === 'trend') return trendOf(listOf(state, project).prompts, url.searchParams, standInNow);
  if (part === 'settings' && below === 'leaving') return leavingUnder(Number(url.searchParams.get('months')));
  if (part === 'settings') return settingsOf(state, project, method, body as SettingsInput);
  if (part === 'export' && state.deleting?.[project]) return refuse(409, 'deletion_runs', 'The answers of this project are being deleted, so no whole export is left.');
  if (part === 'export') return exportOf(state, project, url.searchParams);
  if (part === 'pause' || part === 'resume') return turnTracking(state, project, part);
  if (part === 'imports') return answerImports(state, project, method, below, body as ImportInput);
  if (below && about === 'run' && state.paused?.[project]) return refuse(409, 'project_paused', 'This project is paused, so nothing is asked. Resume it first.');
  if (below && about === 'run') return method === 'POST' ? runNow(state, project, below, body as RunNowInput) : runPrice(state, project, below);
  if (method === 'GET' && below && about === 'slots') return slotsOf(state, project, below);
  if (method === 'POST' && below && about === 'variants') return variant(state, project, below, body as VariantInput);
  if (method === 'POST' && below && about === 'translations') return translate(state, project, below, body as TranslationInput);
  if (method === 'POST' && below === 'paste') return paste(state, project, body as PasteInput);
  if (method === 'POST' && below === 'suggestions') return suggest(state, project, body as SuggestionInput);
  if (method === 'POST') return add(state, project, body as PromptInput);
  if (method === 'PATCH' && below) return change(state, project, below, body as PromptChangeInput);
  if (method === 'GET' && below && about === 'volume') return volumeOf(state, project, below);
  return { status: 200, value: listOf(state, project, url.searchParams.get('branded')) };
}

/** The failed attempts of each route since its last answer, and when the last one failed. */
const routeHealth: Record<string, { failuresInARow: number; failedAt: string }> = {
  'made-up-app': { failuresInARow: 2, failedAt: new Date(standInNow - 40 * minute).toISOString() },
};

/** The middle time from a question to its answer of each route, in seconds. */
const medianSeconds: Record<string, number> = { 'made-up-model': 7, 'made-up-search': 12, 'made-up-app': 41 };

/** What the last day says of a route, in the server's order: failing, late, nothing asked, working. */
function routeCondition(failuresInARow: number, late: number, cameBack: number, lateSince: string | null) {
  if (failuresInARow > 0) return 'failing';
  if (lateSince || late > 0) return 'late';
  if (cameBack === 0) return 'idle';
  return 'ok';
}

/** How the schedule of the project is doing, as the server reads it from the slots of the last day. */
function statusOf(state: VisibilityState, project: string): Answer {
  const deletion = deletionOf(state, project);
  const since = standInNow - day;
  const slots = state.slots[project] ?? [];
  const lastDay = slots.filter((slot) => Date.parse(slot.dueAt) >= since);
  const routes: RouteStatusView[] = Object.keys(state.engines[project] ?? {}).map((route) => {
    const ended = lastDay.filter((slot) => slot.route === route);
    const count = (...states: string[]) => ended.filter((slot) => states.includes(slot.state)).length;
    const answered = count('answered', 'refused', 'empty');
    const failed = count('failed');
    const late = count('late');
    const health = routeHealth[route];
    const failuresInARow = health?.failuresInARow ?? 0;
    const lateSince = state.late?.[project]?.[route] ?? null;
    const condition = routeCondition(failuresInARow, late, answered + failed, lateSince);
    const searches = answered > 0 ? (offered.find((one) => one.route === route)?.searches ?? null) : null;
    return {
      plugin: enginePlugin,
      route,
      state: condition,
      answered,
      failed,
      late,
      failuresInARow,
      failedAt: health?.failedAt ?? null,
      pausedUntil: null,
      lateSince,
      medianSeconds: answered > 0 ? (medianSeconds[route] ?? null) : null,
      searchesShown: searches === 'shown' ? answered : 0,
      searches,
      test: state.tests?.[route] ?? null,
    };
  });
  const waiting = slots.filter((slot) => slot.state === 'planned');
  const queue = {
    due: waiting.filter((slot) => Date.parse(slot.dueAt) <= standInNow).length,
    backingOff: routes.filter((route) => route.state === 'failing').length,
    running: slots.filter((slot) => slot.state === 'running').length,
    collecting: 0,
  };
  const late = lastDay
    .filter((slot) => slot.state === 'late')
    .map((slot) => ({ id: slot.id, promptId: slot.promptId, route: slot.route, dueAt: slot.dueAt }));
  return { status: 200, value: { queue, late, routes, pausedAt: state.paused?.[project] ?? null, held: heldBy(state, project), deletion, ceiling: state.ceiling?.[project] ?? null, leaving: state.keeping?.[project]?.leaving ?? null } };
}

/** What a month cost the project: its asked samples by prompt and engine, at their estimate and at what was reported, and a judge's reading of each answer. */
function spendOf(state: VisibilityState, project: string, month: string | null): Answer {
  const chosen = month ?? new Date(standInNow).toISOString().slice(0, 7);
  if (!/^\d{4}-\d{2}$/.test(chosen)) return refuse(422, 'invalid_month', 'Give the month as YYYY-MM.');
  const texts = new Map((state.prompts[project] ?? []).map((prompt) => [prompt.id, prompt.text]));
  const inMonth = (state.slots[project] ?? []).filter((slot) => asked.has(slot.state) && slot.updatedAt.startsWith(chosen));
  const rows = new Map<string, SpendRowView>();
  for (const slot of inMonth) {
    const key = `${slot.promptId} ${slot.route}`;
    const row = rows.get(key) ?? { promptId: slot.promptId, prompt: texts.get(slot.promptId) ?? '', route: slot.route, plugin: slot.plugin, samples: 0, estimateMicros: 0, reportedSamples: 0, reportedMicros: 0, countedMicros: 0 };
    const reported = slot.reportedCostMicros ?? null;
    row.samples += 1;
    row.estimateMicros += slot.priceMicros ?? 0;
    row.reportedSamples += reported === null ? 0 : 1;
    row.reportedMicros += reported ?? 0;
    row.countedMicros += reported ?? slot.priceMicros ?? 0;
    rows.set(key, row);
  }
  const sorted = [...rows.values()].sort((one, other) => other.countedMicros - one.countedMicros);
  const read = inMonth.filter((slot) => slot.state === 'answered' || slot.state === 'refused' || slot.state === 'empty').length;
  const calls = read === 0 ? [] : [{ kind: 'judge', calls: read, inputTokens: read * 1_200, outputTokens: read * 300, priceMicros: read * judgeMicros }];
  const sum = (of: (row: SpendRowView) => number) => sorted.reduce((total, row) => total + of(row), 0);
  const samplesMicros = sum((row) => row.countedMicros);
  const callsMicros = calls.reduce((total, call) => total + call.priceMicros, 0);
  const deletedMicros = state.deletedMicros?.[project] ?? 0;
  const view = { month: chosen, rows: sorted, deletedMicros, estimateMicros: sum((row) => row.estimateMicros), reportedMicros: sum((row) => row.reportedMicros), samplesMicros, calls, callsMicros, totalMicros: samplesMicros + deletedMicros + callsMicros };
  return { status: 200, value: view };
}

function answerEngines(state: VisibilityState, project: string, method: string, below: string | undefined, body: unknown): Answer {
  if (method === 'POST' && below === 'projection') return projection(state, project, body as EnginesInput);
  if (method === 'PUT' && !below) return saveEngines(state, project, body as EnginesInput);
  return { status: 200, value: enginesView(state, project) };
}
