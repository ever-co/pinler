// SPDX-License-Identifier: Apache-2.0
/** What the person's own page showed of the badge or link back a destination wants. */
import type { DestinationTerms, SubmissionDetail, SubmissionEvent, SubmissionLinkBack } from '@ever-pinler/runtime-api-client/api';
import { displayDate } from './labels.ts';
import { isPaid } from './price.ts';
import { text } from './texts/texts.ts';

export type LinkBackState = SubmissionLinkBack['state'];

const states: readonly string[] = ['found', 'missing', 'gone', 'unreadable'] satisfies LinkBackState[];
const isState = (word: unknown): word is LinkBackState => typeof word === 'string' && states.includes(word);

/** Whether the destination wants a badge or a link back on the plan the person picked. What it asks on its free route
 * alone is not asked on a paid plan. */
export function wantsLinkBack(terms: Pick<DestinationTerms, 'backlink' | 'plans'> | undefined, plan: SubmissionDetail['plan']) {
  const rule = terms?.backlink?.required ?? 'no';
  if (rule === 'free-route') return !isPaid(terms?.plans ?? [], plan);
  return rule !== 'no';
}

export interface LinkBackReading {
  url: string;
  state: LinkBackState;
  /** When the page began to look like this: a later reading that finds the same is not kept. */
  since: string;
}

/** The newest reading in the history of an entry, which comes newest first. */
export function latestLinkBack(events: readonly Pick<SubmissionEvent, 'kind' | 'detail' | 'createdAt'>[]): LinkBackReading | null {
  const event = events.find(({ kind }) => kind === 'link-back');
  if (!event) return null;
  const { url, reason } = event.detail;
  if (typeof url !== 'string' || !isState(reason)) return null;
  return { url, state: reason, since: event.createdAt };
}

/** The page a person just had read in vain, unless the newest reading of the history already says that. The server keeps no
 * such reading of a page that linked back, so without this the old answer would look like the answer to the click. */
export function unreadNow(answer: Pick<SubmissionLinkBack, 'url' | 'state' | 'checkedAt'> | undefined, latest: LinkBackReading | null) {
  if (answer?.state !== 'unreadable') return null;
  const isSaid = latest?.state === 'unreadable' && latest.url === answer.url && displayDate(latest.since) === displayDate(answer.checkedAt);
  return isSaid ? null : answer.url;
}

/** The reading in one sentence, with the page where the sentence names it. */
export function linkBackSaid(state: LinkBackState, values: { page: string; destination: string; day: string }) {
  if (state === 'found') return text('linkBackFound', values);
  if (state === 'missing') return text('linkBackMissing', values);
  const { page, day } = values;
  return state === 'gone' ? text('linkBackGone', { page, day }) : text('linkBackUnreadable', { page, day });
}
