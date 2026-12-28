// A listing check that finds a listed product gone raises listing-removed. Its run is a completed listing check.
// A reply an agent recorded that waits for the person raises outreach-needs-you. Its run is a completed outreach reply.
// A draft an agent or Pinler's writer took over raises pitch-drafted. Its run is a completed pitch draft.
// Pinler's daily read of a mention's page raises mention-live when an agreed page starts naming the product, and
// mention-removed when a live page stops naming it. Its run is a completed placement check.
// submissions-weekly comes once a week when entries changed state, and its run is a completed submission digest.
export type ResearchAlertTrigger = 'run-failed' | 'rank-changed' | 'listing-removed' | 'outreach-needs-you'
  | 'pitch-drafted' | 'mention-live' | 'mention-removed' | 'submissions-weekly';

export interface ResearchAlertEvent {
  version: 1;
  id: string;
  projectId: string;
  runId: string;
  baselineRunId: string | null;
  trigger: ResearchAlertTrigger;
  observedAt: string;
  previousPosition: number | null;
  currentPosition: number | null;
}

/** Operator-installed code. Repeated delivery of the same event ID must produce one logical receipt. */
export interface ResearchAlertSink {
  version: 1;
  capability: 'receive-research-alert';
  id: string;
  name: string;
  deliver(event: Readonly<ResearchAlertEvent>, context: { signal: AbortSignal }): Promise<void>;
}
