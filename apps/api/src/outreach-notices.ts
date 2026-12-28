import type { PitchPurpose, ReplyRequest } from './outreach.js';
import type { PitchOrigin } from './pitches.js';
import { recordPinlerEvent, type Transaction } from './pinler-runs.js';

export const outreachReply = 'outreach-reply';
export const pitchDraft = 'pitch-draft';
export const placementCheck = 'placement-check';

export interface NeedsYou {
  projectId: string;
  threadId: string;
  replyId: string;
  url: string;
  requests: ReplyRequest[];
  observedAt: Date;
}

// A reply an agent recorded that asks for something only the person can decide queues the project's needs-you
// alerts. The reply text stays out of the run; it names the thread and what the reply asks for.
export async function recordNeedsYou(tx: Transaction, reply: NeedsYou) {
  const observation = { kind: 'reply', label: 'Reply', value: 'needs-you', url: reply.url,
    details: { threadId: reply.threadId, requests: reply.requests.map(request => request.kind) } };
  await recordPinlerEvent(tx, { projectId: reply.projectId, capability: outreachReply, seriesKey: 'thread:' + reply.threadId,
    trigger: 'outreach-needs-you', observation, observedAt: reply.observedAt,
    input: { threadId: reply.threadId, replyId: reply.replyId } });
}

export interface Draft {
  projectId: string;
  pitchId: string;
  revision: number;
  purpose: PitchPurpose;
  writer: PitchOrigin;
  url: string;
  observedAt: Date;
}

// A draft an agent or Pinler's writer took over from someone else queues the project's draft alerts. Later saves by
// the same writer raise nothing, so an agent polishing its text does not repeat the alert.
export async function recordDraft(tx: Transaction, draft: Draft) {
  const observation = { kind: 'pitch', label: 'Pitch', value: 'draft', url: draft.url,
    details: { pitchId: draft.pitchId, purpose: draft.purpose, writer: draft.writer } };
  await recordPinlerEvent(tx, { projectId: draft.projectId, capability: pitchDraft, seriesKey: 'pitch:' + draft.pitchId,
    trigger: 'pitch-drafted', observation, observedAt: draft.observedAt,
    input: { pitchId: draft.pitchId, revision: draft.revision } });
}

export interface LostMention {
  projectId: string;
  threadId: string;
  url: string;
  problem: string | null;
  observedAt: Date;
}

export interface FoundMention {
  projectId: string;
  threadId: string;
  url: string;
  observedAt: Date;
}

// An agreed page that Pinler's own daily read finds naming the product queues the project's mention-live alerts.
export async function recordFoundMention(tx: Transaction, found: FoundMention) {
  const observation = { kind: 'mention', label: 'Mention', value: 'live', url: found.url,
    details: { threadId: found.threadId } };
  await recordPinlerEvent(tx, { projectId: found.projectId, capability: placementCheck,
    seriesKey: 'placement:' + found.threadId, trigger: 'mention-live', observation, observedAt: found.observedAt,
    input: { threadId: found.threadId, url: found.url } });
}

// A live mention that Pinler's own daily read finds gone queues the project's mention-removed alerts.
export async function recordLostMention(tx: Transaction, lost: LostMention) {
  const observation = { kind: 'mention', label: 'Mention', value: 'removed', url: lost.url,
    details: { threadId: lost.threadId, problem: lost.problem } };
  await recordPinlerEvent(tx, { projectId: lost.projectId, capability: placementCheck,
    seriesKey: 'placement:' + lost.threadId, trigger: 'mention-removed', observation, observedAt: lost.observedAt,
    input: { threadId: lost.threadId, url: lost.url } });
}
