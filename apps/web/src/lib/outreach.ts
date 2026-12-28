import type { Pitch } from './pitches';

export type ThreadState = 'sent' | 'replied' | 'needs-you' | 'agreed' | 'live' | 'removed' | 'declined' | 'no-answer'
  | 'redirected';
export type ReplyOrigin = 'person' | 'agent';
export type ReplyRequestKind = 'price' | 'paid-placement' | 'link-exchange' | 'guest-post';

export const replyMaxLength = 20000;
export const followUpLimits = { minDays: 2, maxDays: 30, maxFollowUps: 2 };
export const settableThreadStates = ['sent', 'replied', 'needs-you', 'agreed', 'live', 'removed', 'declined',
  'no-answer'] as const;
export type SettableThreadState = (typeof settableThreadStates)[number];

export type OutreachReportLine = {
  threadId: string;
  prospectId: string;
  page: string;
  host: string;
  title: string | null;
  recipient: string | null;
  state: ThreadState;
  sentAt: string | null;
  followUpsSent: number;
  lastReplyAt: string | null;
  placementUrl: string | null;
  placementCheckedAt: string | null;
  placementProblem: string | null;
  updatedAt: string;
};

export const threadStateLabels: Record<ThreadState, string> = {
  'sent': 'Waiting for an answer',
  'replied': 'They answered',
  'needs-you': 'Needs you',
  'agreed': 'Agreed',
  'live': 'Live',
  'removed': 'Removed',
  'declined': 'Declined',
  'no-answer': 'No answer',
  'redirected': 'Redirected',
};

// A redirected thread continues in the pitch to the new address, so the screen offers no state for it.
export function settableState(state: ThreadState): SettableThreadState | null {
  if (state === 'redirected') return null;
  return state;
}

export interface FollowUpSettings {
  days: number;
  limit: number;
}

export interface ReplyRequest {
  kind: ReplyRequestKind;
  found: string;
  message: string;
}

export interface OutreachThread {
  id: string;
  prospectId: string;
  prospect: { address: string; host: string; title: string | null };
  openingPitchId: string;
  recipient: string | null;
  recipientName: string | null;
  subject: string;
  targetUrl: string;
  state: ThreadState;
  reasons: ReplyRequest[];
  followUpsSent: number;
  followUpDue: boolean;
  followUpDueAt: string | null;
  readsAsNoAnswer: boolean;
  lastOutgoingAt: string | null;
  lastIncomingAt: string | null;
  note: string | null;
  placementUrl: string | null;
  placementCheckedAt: string | null;
  placementProblem: string | null;
  revision: number;
  createdAt: string;
  updatedAt: string;
}

export interface OutreachReply {
  id: string;
  threadId: string;
  text: string;
  receivedAt: string;
  origin: ReplyOrigin;
  requests: ReplyRequest[];
  createdAt: string;
}

export interface OutreachThreadList {
  threads: OutreachThread[];
  total: number;
  followUpsDue: number;
  limit: number;
  offset: number;
}

export interface OutreachThreadDetail extends OutreachThread {
  replies: OutreachReply[];
  messages: Pitch[];
}

const stateLines: Record<ThreadState, string> = {
  'sent': 'Waiting for their answer.',
  'replied': 'They answered.',
  'needs-you': 'They asked for something only you can decide. Answer them from your mail app.',
  'agreed': 'They agreed. There is nothing more to send.',
  'live': 'Their page carries the mention.',
  'removed': 'Their page no longer carries the mention.',
  'declined': 'They declined.',
  'no-answer': 'No answer came.',
  'redirected': 'They pointed to another address, and a new pitch was opened for it.',
};

function followUpLine(thread: OutreachThread) {
  if (thread.readsAsNoAnswer) return 'The last follow-up got no answer either.';
  if (thread.followUpDue) return 'A follow-up is due.';
  if (!thread.followUpDueAt) return '';
  return 'A follow-up is due on ' + thread.followUpDueAt.slice(0, 10) + '.';
}

export function threadLine(thread: OutreachThread) {
  const state = stateLines[thread.state];
  if (thread.state !== 'sent') return state;
  const followUp = followUpLine(thread);
  if (!followUp) return state;
  return state + ' ' + followUp;
}

export function followUpSettingsLine(settings: FollowUpSettings) {
  if (settings.limit === 0) return 'Follow-ups are off.';
  return 'A follow-up comes due after ' + settings.days + ' days without an answer, at most ' + settings.limit
    + ' per thread.';
}

// Each state in the order the panel lists them, with how many report lines are in it. Empty states are left out.
export function outreachReportCounts(lines: OutreachReportLine[]) {
  const states = Object.keys(threadStateLabels) as ThreadState[];
  const counts: { state: ThreadState; count: number }[] = [];
  for (const state of states) {
    const count = lines.filter(line => line.state === state).length;
    if (count > 0) counts.push({ state, count });
  }
  return counts;
}

// The API sets followUpDue and readsAsNoAnswer only on a thread still waiting for an answer.
export function threadBadge(thread: OutreachThread) {
  if (thread.followUpDue) return 'Follow-up due';
  if (thread.readsAsNoAnswer) return 'No answer to follow-ups';
  return threadStateLabels[thread.state];
}

export function followUpsDueLine(count: number) {
  if (count === 1) return '1 follow-up is due.';
  return count + ' follow-ups are due.';
}

// A follow-up is due only while the other side has not answered.
export function followUpDueFor(thread: Pick<OutreachThread, 'state' | 'followUpDue'>) {
  return thread.state === 'sent' && thread.followUpDue;
}

export function dueThreads<T extends Pick<OutreachThread, 'state' | 'followUpDue'>>(threads: T[]) {
  return threads.filter(followUpDueFor);
}

export function preparedFollowUpsLine(count: number) {
  if (count === 1) return 'Prepared 1 follow-up draft. Write it, then approve it.';
  return 'Prepared ' + count + ' follow-up drafts. Write each one, then approve them together under Approve several.';
}

// An empty field removes the page.
export function placementValue(text: string) {
  const address = text.trim();
  if (!address) return null;
  return address;
}
