// SPDX-License-Identifier: Apache-2.0
// The rules and the sentences of the buyer questions a person writes, apart from their screen.
import type { BuyerQuestion, BuyerQuestions, BuyerQuestionSource } from '@ever-pinler/runtime-api-client/api';
import { text } from './texts/texts.ts';

export const mentionLimits = { questions: 50, questionLength: 300, competitors: 10 };
/** How much of a question that is too long its message shows. */
const shownOfLong = 60;

/** A question as the server keeps it: one space between its words. */
const asKept = (question: string) => question.trim().replace(/\s+/g, ' ');

/** What makes two questions the same one, whatever their case. */
export const textKey = (question: string) => asKept(question).toLowerCase();

const isAskedOnSchedule = (item: BuyerQuestion) => item.routes.some((route) => route.enabled === true);

/** Saved questions the edited list leaves out while a schedule still asks them. Saving pauses those schedules. */
export function scheduledRemovals(saved: Pick<BuyerQuestions, 'questions'>, questions: readonly string[]): number {
  const kept = new Set(questions.map(asKept));
  const removed = saved.questions.filter((item) => !kept.has(item.question));
  return removed.filter(isAskedOnSchedule).length;
}

export function removalLine(count: number): string {
  if (count === 1) return text('removedOne');
  return text('removedMany', { count });
}

export const pausedLine = (paused: number) => text('paused', { count: paused });

/** What keeps the lists from being saved, or nothing. */
export function listProblem(questions: readonly string[], competitors: readonly string[]): string | undefined {
  const extraQuestions = questions.length - mentionLimits.questions;
  if (extraQuestions > 0) return text('tooManyQuestions', { extra: extraQuestions });
  const long = questions.find((question) => question.length > mentionLimits.questionLength);
  if (long) return text('questionTooLong', { start: long.slice(0, shownOfLong) });
  const extraCompetitors = competitors.length - mentionLimits.competitors;
  if (extraCompetitors > 0) return text('tooManyCompetitors', { extra: extraCompetitors });
  return undefined;
}

/** The typed list with the picked suggestions below it, each question once. */
export function withAdded(questions: readonly string[], picked: readonly string[]): string {
  const known = new Set(questions.map(textKey));
  const fresh = picked.filter((question) => !known.has(textKey(question)));
  return [...questions, ...fresh].join('\n');
}

/** What a suggestion was made from, such as "From keyword research: salon booking". */
export function basisLine(suggestion: { source: BuyerQuestionSource; basis: string }): string {
  return text('basedOn', { source: text(`source.${suggestion.source}`), basis: suggestion.basis });
}

export function competitorsLine(competitors: readonly string[]): string {
  if (competitors.length === 0) return text('noCompetitors');
  return text('readAgainst', { sites: competitors.join(', ') });
}
