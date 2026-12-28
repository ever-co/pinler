// SPDX-License-Identifier: Apache-2.0
// The lines and the rules of an article, apart from its screen.
import { displayTime, inEnglish } from '@ever-pinler/runtime-strings';
import { text } from '../texts/texts.ts';

export type ArticleState = 'draft' | 'approved';
export type ArticleOrigin = 'agent' | 'manual' | 'pinler' | 'template';

export interface ArticleCheck {
  code: string;
  severity: 'blocking' | 'warning';
  message: string;
}

/** What a list says about an article. */
export interface ArticleFacts {
  slug: string;
  wordCount: number;
  state: ArticleState;
  revision: number;
  publishedRevision: number | null;
}

/** The word of the server for an article somebody else saved meanwhile. */
export const changedMeanwhile = 'article_changed';

/** How many sources an article holds. */
export const mostSources = 50;

/** What a person can write in an article. */
export interface ArticleFields {
  title: string;
  slug: string;
  metaDescription: string;
  markdown: string;
  sources: string[];
}

export const originLabel = (origin: ArticleOrigin): string => text(`origin.${origin}`);

/** What keeps the sources from being saved, or nothing. */
export function sourcesProblem(sources: readonly string[]): string | undefined {
  const extra = sources.length - mostSources;
  if (extra <= 0) return undefined;
  return text('tooManySources', { extra });
}

/** One check code can come back once per finding, such as one per quote missing from the page. */
export const checkKey = ({ code }: Pick<ArticleCheck, 'code'>, index: number): string => `${code}-${index}`;

export function checksLabel(blocking: number, warnings: number): string {
  const parts: string[] = [];
  if (blocking > 0) parts.push(text('toFix', { count: blocking }));
  if (warnings > 0) parts.push(text('warnings', { count: warnings }));
  if (parts.length === 0) return text('allChecksPass');
  return parts.join(', ');
}

function stateLabel({ state, revision, publishedRevision }: ArticleFacts): string {
  if (publishedRevision === revision) return text('published');
  return text(`state.${state}`);
}

/** A version other than this one is what sites show until this one is published. */
export function olderVersionLive({ revision, publishedRevision }: Pick<ArticleFacts, 'revision' | 'publishedRevision'>): boolean {
  return publishedRevision !== null && publishedRevision !== revision;
}

export function articleLine(article: ArticleFacts): string {
  const { slug, wordCount, revision, publishedRevision } = article;
  const words = text('words', { count: wordCount, words: inEnglish.number(wordCount) });
  const parts = [`/${slug}`, words, stateLabel(article), text('version', { version: revision })];
  if (publishedRevision !== null && olderVersionLive(article)) parts.push(text('versionLive', { version: publishedRevision }));
  return parts.join(' · ');
}

interface SavedVersion {
  revision: number;
  origin: ArticleOrigin;
  wordCount: number;
  createdAt: string;
}

/** Which version it is, who wrote it, how long it is and when it was saved. */
export function versionLine({ revision, origin, wordCount, createdAt }: SavedVersion): string {
  return text('versionLine', {
    count: wordCount,
    version: revision,
    author: originLabel(origin),
    words: inEnglish.number(wordCount),
    time: displayTime(createdAt),
  });
}

/** A field of a form writes every line break in one way, whatever was saved. */
const asInAField = (words: string) => words.replace(/\r\n?/g, '\n');

/** Only the fields a person changed, so an unchanged form saves nothing new. */
export function articleChanges(article: ArticleFields, form: ArticleFields): Partial<ArticleFields> {
  const changes: Partial<ArticleFields> = {};
  if (form.title !== article.title) changes.title = form.title;
  if (form.slug !== article.slug) changes.slug = form.slug;
  if (form.metaDescription !== article.metaDescription) changes.metaDescription = form.metaDescription;
  if (asInAField(form.markdown) !== asInAField(article.markdown)) changes.markdown = form.markdown;
  if (form.sources.join('\n') !== article.sources.join('\n')) changes.sources = form.sources;
  return changes;
}
