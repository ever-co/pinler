// SPDX-License-Identifier: Apache-2.0
// What the press releases page knows without asking: the choices, the limits of each field, what an edit changes, and
// the names of the release and of its file.
import type {
  JournalistArticle,
  PressOutlet,
  PressPickup,
  PressQuote,
  PressRelease,
  PressReleaseUpdateInput,
  ToolboxRun,
} from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { priceWords } from './price.ts';
import { text } from './texts/texts.ts';

export type PressState = PressRelease['state'];
export type PressKind = PressRelease['kind'];
export type PressFormat = 'text' | 'markdown' | 'html';

export const pressStates: readonly PressState[] = ['draft', 'approved', 'archived'];
export const pressKinds: readonly PressKind[] = ['launch', 'version', 'milestone', 'partnership', 'funding', 'event', 'other'];
export const pressFormats: readonly PressFormat[] = ['text', 'markdown', 'html'];

/** One page of the list. */
export const pressPageSize = 20;

export const pressLimits = {
  headline: 120,
  subheading: 300,
  city: 120,
  body: 12000,
  quotes: 5,
  quoteText: 600,
  speaker: 120,
  role: 160,
  evidence: 10,
  about: 2000,
  contactName: 120,
} as const;

const formatFiles: Record<PressFormat, { extension: string; mediaType: string }> = {
  text: { extension: 'txt', mediaType: 'text/plain;charset=utf-8' },
  markdown: { extension: 'md', mediaType: 'text/markdown;charset=utf-8' },
  html: { extension: 'html', mediaType: 'text/html;charset=utf-8' },
};

export const pressStateLabel = (state: PressState) => text(`pressState.${state}`);
export const pressKindLabel = (kind: PressKind) => text(`pressKind.${kind}`);
export const pressFormatLabel = (format: PressFormat) => text(`pressFormat.${format}`);

/** The form holds text only: an empty optional field means none, and evidence is one address per line. */
export interface PressFields {
  kind: PressKind;
  headline: string;
  subheading: string;
  city: string;
  releaseDate: string;
  body: string;
  quotes: PressQuote[];
  evidence: string;
  about: string;
  contactName: string;
  contactEmail: string;
}

export type PressChanges = Omit<PressReleaseUpdateInput, 'revision'>;

export const emptyQuote: PressQuote = { text: '', speaker: '', role: '', confirmed: false };

export function kindOf(value: string): PressKind {
  return pressKinds.find((kind) => kind === value) ?? 'other';
}

export function formatOf(value: string): PressFormat {
  return pressFormats.find((format) => format === value) ?? 'text';
}

export function stateOf(value: string): PressState {
  return pressStates.find((state) => state === value) ?? 'draft';
}

export function fieldsOf(release: PressRelease): PressFields {
  return {
    kind: release.kind,
    headline: release.headline,
    subheading: release.subheading ?? '',
    city: release.city,
    releaseDate: release.releaseDate ?? '',
    body: release.body,
    quotes: release.quotes,
    evidence: release.evidence.join('\n'),
    about: release.about,
    contactName: release.contactName,
    contactEmail: release.contactEmail ?? '',
  };
}

function orNull(value: string) {
  const trimmed = value.trim();
  return trimmed || null;
}

/** Other words need the speaker's agreement again. */
export function changedQuote(quote: PressQuote, change: Partial<PressQuote>): PressQuote {
  const reworded = change.text !== undefined && change.text !== quote.text;
  const next = { ...quote, ...change };
  if (reworded) next.confirmed = false;
  return next;
}

/** Only the fields that differ from the saved release; a quote without words is left out. */
export function pressChanges(release: PressRelease, fields: PressFields): PressChanges {
  const wanted: Required<PressChanges> = {
    kind: fields.kind,
    headline: fields.headline.trim(),
    subheading: orNull(fields.subheading),
    city: fields.city.trim(),
    releaseDate: orNull(fields.releaseDate),
    body: fields.body,
    quotes: fields.quotes.filter((quote) => quote.text.trim()),
    evidence: fields.evidence
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean),
    about: fields.about.trim(),
    contactName: fields.contactName.trim(),
    contactEmail: orNull(fields.contactEmail),
  };
  const changed = Object.entries(wanted).filter(
    ([name, value]) => JSON.stringify(value) !== JSON.stringify(release[name as keyof PressChanges]),
  );
  return Object.fromEntries(changed);
}

export function pressName(release: Pick<PressRelease, 'headline'>) {
  return release.headline || text('untitledRelease');
}

export function pressApproveHint(release: Pick<PressRelease, 'checks'>, unsaved: boolean) {
  if (unsaved) return text('saveEditsFirst');
  const blocking = release.checks.filter((check) => check.severity === 'blocking').length;
  if (blocking === 1) return text('fixTheCheck');
  if (blocking > 1) return text('fixTheChecks', { count: blocking });
  return null;
}

export function pressFile(release: Pick<PressRelease, 'headline'>, format: PressFormat) {
  const words = release.headline
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 60);
  const { extension, mediaType } = formatFiles[format];
  return { name: `press-release-${words || 'draft'}.${extension}`, mediaType };
}

export function bodyWords(body: string) {
  const count = body.split(/\s+/).filter(Boolean).length;
  if (count === 1) return text('oneWord');
  return text('words', { count });
}

/** Which releases of the list show, as `1–20 of 45`; nothing when the page is empty. */
export function pageRange(list: { offset: number; total: number }, shown: number) {
  if (!shown) return '';
  return text('pageRange', { first: list.offset + 1, last: list.offset + shown, total: list.total });
}

/** The first price of a news service, as `$99 a release` or `From €49 a month`, or its cost in one word. */
export function outletPrice(outlet: Pick<PressOutlet, 'cost' | 'plans'>) {
  const plan = outlet.plans.find((one) => one.price !== null);
  const priced = plan && priceWords(plan, (amount) => text('pricePer.once', { amount }));
  return priced ?? text(`outletCost.${outlet.cost}`);
}

/** What a news service thinks of generated text. */
export const outletRule = (outlet: Pick<PressOutlet, 'generatedText'>) => text(`generatedText.${outlet.generatedText}`);

/** What the last read of a page found. */
export const pickupState = (pickup: Pick<PressPickup, 'state'>) => text(`pickupState.${pickup.state}`);

/** The page's link to the product, with the rel words that say what it is worth. */
export function pickupLink(pickup: Pick<PressPickup, 'linkHref' | 'linkRel'>) {
  if (!pickup.linkHref) return text('noProductLink');
  if (pickup.linkRel.length === 0) return text('productLink');
  return text('productLinkRel', { words: pickup.linkRel.join(', ') });
}

/** The referring domains of the page's site, or that they were not measured. */
export function pickupDomains(pickup: Pick<PressPickup, 'referringDomains'>) {
  const reading = pickup.referringDomains;
  if (!reading) return text('domainsUnmeasured');
  return text('siteDomains', { count: reading.value });
}

/** An engine as its maker writes it, or its stored name as words. */
export function engineName(engine: string) {
  const known: Record<string, string> = {
    chatgpt: text('engine.chatgpt'),
    google_ai_mode: text('engine.googleAiMode'),
    google_ai_overview: text('engine.googleAiOverviews'),
  };
  const words = engine.replaceAll('_', ' ');
  return known[engine] ?? words.charAt(0).toUpperCase() + words.slice(1);
}

/** How often AI answers cited the page, by which engines, and nothing for a page they never cited. */
export function pickupCited(pickup: Pick<PressPickup, 'citations'>) {
  const cited = pickup.citations;
  if (!cited?.times) return null;
  return text('pickupCited', { count: cited.times, engines: cited.engines.map(engineName).join(', ') });
}

/** The first questions whose answers cited the page. */
export function pickupQuestions(pickup: Pick<PressPickup, 'citations'>) {
  const questions = pickup.citations?.questions.slice(0, 3) ?? [];
  return questions.length > 0 ? text('pickupQuestions', { questions: questions.join(' · ') }) : null;
}

/** How many of the pages AI answers cited, and nothing where that is not known of every page. */
export function citedPages(pickups: readonly Pick<PressPickup, 'citations'>[]) {
  const cited = pickups.filter((pickup) => pickup.citations?.times).length;
  if (cited === 0) return pickups.length === 0 || pickups.some((pickup) => !pickup.citations) ? null : text('citedNone');
  return text('citedPages', { count: pickups.length, cited });
}

/** The most articles one reading of bylines takes. */
export const mostArticles = 20;

/** The https addresses of the articles a news search found, each once, the first 20. */
export function articlesOf(result: unknown): string[] {
  const rows = Array.isArray(result) ? result : [];
  const urls = rows
    .map((row: unknown) => (typeof row === 'object' && row !== null ? (row as { url?: unknown }).url : undefined))
    .filter((url): url is string => typeof url === 'string' && url.startsWith('https://'));
  return [...new Set(urls)].slice(0, mostArticles);
}

/** The addresses a person pasted, one a line, the https ones each once. */
export function pastedArticles(pasted: string): string[] {
  const urls = pasted
    .split(/\s+/)
    .map((line) => line.trim())
    .filter((line) => line.startsWith('https://'));
  return [...new Set(urls)];
}

/** Why a news search gave no articles to read, or nothing when it did. */
export function searchNote(run: Pick<ToolboxRun, 'state' | 'error' | 'result'>): string | undefined {
  if (run.state === 'working') return text('newsSearchWorking');
  if (run.state === 'nothing') return text('newsSearchNothing');
  if (run.state === 'failed') return text('newsSearchFailed', { reason: run.error?.message ?? '' });
  if (articlesOf(run.result).length === 0) return text('newsSearchNoArticles');
  return undefined;
}

/** What an article is called: its headline, or its address when the page gives none. */
export function articleTitle(article: Pick<JournalistArticle, 'headline' | 'url'>): string {
  return article.headline ?? article.url;
}

/** The day an article was published, when the page gives a date that reads as one. */
export function articleDay(article: Pick<JournalistArticle, 'publishedAt'>): string | undefined {
  const day = article.publishedAt ? new Date(article.publishedAt) : undefined;
  if (!day || Number.isNaN(day.getTime())) return undefined;
  return inBrowserLanguage.moment(day, { dateStyle: 'medium' });
}
