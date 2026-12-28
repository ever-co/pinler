// SPDX-License-Identifier: Apache-2.0
/** The questions Pinler answered itself, and where they stand between the messages of a conversation. */
import type { OwnQuestion, Placed } from '@ever-pinler/contract-feature';
import type { ChatMessage } from '@ever-pinler/runtime-api-client/api';

/** One such question with its answer. It is kept in this page only: a new chat, or loading the page again, ends it. */
export interface OwnTurn {
  id: string;
  question: Placed<OwnQuestion>;
  /** The question as it stands in the conversation. */
  words: string;
  /** What was typed on the start page, when the answer is about that. */
  request?: string;
  /** The message it was asked after, or nothing at the start of a conversation. */
  after?: string;
}

/** How many of them a conversation keeps. */
const mostTurns = 30;

export const withTurn = (turns: readonly OwnTurn[], turn: OwnTurn): readonly OwnTurn[] => [...turns.slice(1 - mostTurns), turn];

export const isOwnTurn = (item: ChatMessage | OwnTurn): item is OwnTurn => 'question' in item;

/**
 * The conversation in its order. A message that is written again gets a new id, so what was asked after the old one
 * moves to the end. The objects stay the same ones, so an answer that is open stays as it is.
 */
export function threadOf(messages: readonly ChatMessage[], turns: readonly OwnTurn[]): (ChatMessage | OwnTurn)[] {
  const known = new Set(messages.map((message) => message.id));
  const askedAfter = (id?: string) => turns.filter((turn) => turn.after === id);
  const moved = turns.filter((turn) => turn.after !== undefined && !known.has(turn.after));
  return [...askedAfter(), ...messages.flatMap((message) => [message, ...askedAfter(message.id)]), ...moved];
}
