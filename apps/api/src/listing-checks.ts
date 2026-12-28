import { recordPinlerEvent, type Transaction } from './pinler-runs.js';

export const listingCheck = 'listing-check';

export interface Removal {
  projectId: string;
  submissionId: string;
  destinationId: string;
  url: string;
  reason: string;
  observedAt: Date;
}

// A listing that went away is kept as a completed listing check run, the record an alert names, and queues the
// project's removal alerts. Only a removal is recorded, so run history gains one run per listing lost.
export async function recordRemoval(tx: Transaction, removal: Removal) {
  const observation = { kind: 'listing', label: 'Listing', value: 'removed', url: removal.url,
    details: { destinationId: removal.destinationId, reason: removal.reason } };
  await recordPinlerEvent(tx, { projectId: removal.projectId, capability: listingCheck,
    seriesKey: 'listing:' + removal.submissionId, trigger: 'listing-removed', observation, observedAt: removal.observedAt,
    input: { submissionId: removal.submissionId, destinationId: removal.destinationId, url: removal.url } });
}
