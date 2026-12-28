import type { ListingPage } from './listing-reader.js';
import { pitchChecks, pitchLimits, type PitchCheck, type PitchCheckRules, type PitchContext, type PitchDraft }
  from './pitches.js';

export const threadStates = ['sent', 'replied', 'needs-you', 'agreed', 'live', 'removed', 'declined', 'no-answer',
  'redirected'] as const;
export type ThreadState = (typeof threadStates)[number];
// A thread is redirected only with the new address its reply gave, which opens the pitch to that address.
export const settableThreadStates: ThreadState[] = threadStates.filter(state => state !== 'redirected');
export const pitchPurposes = ['pitch', 'follow-up', 'answer'] as const;
export type PitchPurpose = (typeof pitchPurposes)[number];
export const replyOrigins = ['person', 'agent'] as const;
export type ReplyOrigin = (typeof replyOrigins)[number];
export const replyRequestKinds = ['price', 'paid-placement', 'link-exchange', 'guest-post'] as const;
export type ReplyRequestKind = (typeof replyRequestKinds)[number];

export const outreachLimits = { replyText: 20_000, note: 300 };
export const followUpDefaults = { days: 5, limit: 2 };
export const followUpRanges = { days: { min: 2, max: 30 }, limit: { min: 0, max: 2 } };
const dayMs = 24 * 60 * 60 * 1000;

// Something a reply asks for that only the person can decide.
export interface ReplyRequest {
  kind: ReplyRequestKind;
  found: string;
  message: string;
}

export interface FollowUpSettings {
  days: number;
  limit: number;
}

export interface ThreadTiming {
  state: ThreadState;
  followUpsSent: number;
  lastOutgoingAt: Date | null;
}

const amount = /[$€£¥]\s?\d+(?:[.,]\d+)?|\b\d+(?:[.,]\d+)?\s?(?:usd|eur|euros?|dollars?|gbp|pounds?)\b/i;
const priceWords = /\b(?:fees?|prices?|pricing|rate card|(?:our|my|the) rates?|invoice|paypal|payment|charges?)\b/i;
const paidPlacement = new RegExp('\\b(?:sponsor(?:ed|ship)?|paid (?:posts?|placements?|links?|mentions?|articles?|'
  + 'listings?|reviews?)|advertorials?|advertis(?:e|ing|ement))\\b', 'i');
const linkExchange = new RegExp('\\b(?:link exchanges?|exchange links|swap links|link swaps?|links? back|'
  + 'backlinks? to (?:us|our)|link to (?:us|our (?:site|page|blog))|reciprocal(?: links?)?)\\b', 'i');
const guestPost = /\b(?:guest (?:posts?|articles?|blogs?|blogging|contributions?)|write for us|contributor posts?)\b/i;

// An amount is shown before a word such as "fee", as it says more about what is asked.
const requestRules: { kind: ReplyRequestKind; patterns: RegExp[]; message: string }[] = [
  { kind: 'price', patterns: [amount, priceWords], message: 'It names a price or a fee' },
  { kind: 'paid-placement', patterns: [paidPlacement], message: 'It offers a sponsored or paid placement' },
  { kind: 'link-exchange', patterns: [linkExchange], message: 'It asks for a link back or a link exchange' },
  { kind: 'guest-post', patterns: [guestPost], message: 'It offers a guest post' },
];

function firstMatch(patterns: RegExp[], text: string) {
  for (const pattern of patterns) {
    const match = pattern.exec(text);
    if (match) return match[0].trim();
  }
  return null;
}

// Fixed rules, so the same reply always reads the same way. An ordinary reply returns nothing.
export function replyRequests(text: string): ReplyRequest[] {
  const found: ReplyRequest[] = [];
  for (const rule of requestRules) {
    const words = firstMatch(rule.patterns, text);
    if (words === null) continue;
    found.push({ kind: rule.kind, found: words, message: rule.message + ' ("' + words + '").' });
  }
  return found;
}

// A reply that asks for any of these waits for the person: Pinler and agents draft nothing for it.
export function stateAfterReply(requests: ReplyRequest[]): ThreadState {
  if (requests.length) return 'needs-you';
  return 'replied';
}

// A reply pasted late, older than the last message of the thread, is kept without changing who wrote last.
export function replyIsLatest(thread: { lastOutgoingAt: Date | null; lastIncomingAt: Date | null }, receivedAt: Date) {
  const times = [thread.lastOutgoingAt, thread.lastIncomingAt].filter((time): time is Date => time !== null);
  return times.every(time => time.getTime() <= receivedAt.getTime());
}

// When the next follow-up may go out, or null when none is due in this state or the limit was reached.
export function followUpDueAt(thread: ThreadTiming, settings: FollowUpSettings) {
  if (thread.state !== 'sent') return null;
  if (!thread.lastOutgoingAt) return null;
  const underLimit = thread.followUpsSent < settings.limit;
  if (!underLimit) return null;
  return new Date(thread.lastOutgoingAt.getTime() + settings.days * dayMs);
}

export function followUpDue(thread: ThreadTiming, settings: FollowUpSettings, now: Date) {
  const dueAt = followUpDueAt(thread, settings);
  if (!dueAt) return false;
  return dueAt.getTime() <= now.getTime();
}

// A thread whose last message went out at or before this time has waited long enough for a follow-up.
export function followUpCutoff(settings: FollowUpSettings, now: Date) {
  return new Date(now.getTime() - settings.days * dayMs);
}

// After the last follow-up and one more delay, the thread reads as no answer. The person or agent records it.
export function readsAsNoAnswer(thread: ThreadTiming, settings: FollowUpSettings, now: Date) {
  if (thread.state !== 'sent') return false;
  if (!thread.lastOutgoingAt) return false;
  const limitReached = thread.followUpsSent >= settings.limit;
  if (!limitReached) return false;
  const quietUntil = thread.lastOutgoingAt.getTime() + settings.days * dayMs;
  return quietUntil <= now.getTime();
}

// Follow-ups and answers keep the thread's subject, so mail apps group them with the first message.
export function replySubject(subject: string) {
  const trimmed = subject.trim();
  if (!trimmed) return '';
  const answered = /^re\s*:/i.test(trimmed);
  if (answered) return trimmed;
  return ('Re: ' + trimmed).slice(0, pitchLimits.subject);
}

// Only the first message must link one of the project's pages; a follow-up or an answer refers back to it.
// Quotes are checked in every message that quotes something.
export function checkRules(purpose: PitchPurpose): PitchCheckRules {
  return { ownLink: purpose === 'pitch' };
}

export function outreachChecks(draft: PitchDraft, context: PitchContext, purpose: PitchPurpose): PitchCheck[] {
  return pitchChecks(draft, context, checkRules(purpose));
}

// What a quote may come from: the page, and for an answer also the replies it answers.
export function quoteSource(purpose: PitchPurpose, pageText: string | null, replies: string[]) {
  const answersReplies = purpose === 'answer' && replies.length > 0;
  if (!answersReplies) return pageText;
  const sources = [pageText ?? '', ...replies].filter(Boolean);
  return sources.join('\n\n');
}

// The next step to take in a thread, said when a fresh pitch to the same prospect is refused.
export function threadNextStep(state: ThreadState) {
  const steps: Record<ThreadState, string> = {
    'sent': 'This prospect already has a thread waiting for an answer. Prepare a follow-up in it once one is due.',
    'replied': 'This prospect answered in its thread. Draft an answer there.',
    'needs-you': 'This prospect answered with a request only you can decide. Answer it yourself from your mail app, '
      + 'then set the thread\'s state.',
    'agreed': 'This prospect agreed in its thread. There is nothing more to send.',
    'live': 'This prospect\'s page carries the mention. There is nothing more to send.',
    'removed': 'This prospect\'s page no longer carries the mention. Answer them yourself from your mail app, then '
      + 'set the thread\'s state.',
    'declined': 'This prospect declined in its thread. Change the thread\'s state if they change their mind.',
    'no-answer': 'This prospect\'s thread got no answer. Record their reply in it if one comes.',
    'redirected': 'This prospect\'s thread was redirected to another address. Use the pitch it opened.',
  };
  return steps[state];
}

// A page that names the product makes the thread live; a live page that stops naming it, or disappears, makes it
// removed. A page Pinler cannot read leaves the state as it is, for the person to confirm by hand.
export function placementResult(state: ThreadState, page: ListingPage, name: string): {
  state: ThreadState; problem: string | null;
} {
  if (page.state === 'unreadable') {
    return { state, problem: 'Pinler could not read the page. Open it, and set the state to Live if it names ' + name
      + '.' };
  }
  if (page.mentions) return { state: 'live', problem: null };
  let problem = 'The page does not mention ' + name + '.';
  if (page.state === 'gone') problem = 'The page is gone.';
  let next = state;
  if (state === 'live') next = 'removed';
  return { state: next, problem };
}
