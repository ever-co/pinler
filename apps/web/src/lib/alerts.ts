interface AlertFacts {
  trigger: string;
  previousPosition: number | null;
  currentPosition: number | null;
  providerId: string;
  capability: string;
  scheduleId: string | null;
}

const submissionTriggers = ['listing-removed', 'submissions-weekly'];

export function linksToSubmissions(trigger: string) {
  return submissionTriggers.includes(trigger);
}

export function alertHeadline(alert: AlertFacts) {
  if (alert.trigger === 'rank-changed') {
    return 'Organic rank moved from ' + alert.previousPosition + ' to ' + alert.currentPosition;
  }
  if (alert.trigger === 'listing-removed') return 'A destination no longer lists this product';
  if (alert.trigger === 'outreach-needs-you') return 'A reply needs you';
  if (alert.trigger === 'pitch-drafted') return 'A draft is ready to read';
  if (alert.trigger === 'mention-live') return 'A page now mentions this product';
  if (alert.trigger === 'mention-removed') return 'A page no longer mentions this product';
  if (alert.trigger === 'submissions-weekly') return 'Submissions changed this week';
  return 'Research check failed';
}

// Pinler checks sent entries, reads recorded replies, notes new drafts and sums up the week on its own, so none of them
// names a provider or research schedule.
export function alertSource(alert: AlertFacts) {
  if (alert.trigger === 'listing-removed') return 'Listing check';
  if (alert.trigger === 'outreach-needs-you') return 'Outreach reply';
  if (alert.trigger === 'pitch-drafted') return 'Pitch draft';
  if (alert.trigger === 'mention-live') return 'Placement check';
  if (alert.trigger === 'mention-removed') return 'Placement check';
  if (alert.trigger === 'submissions-weekly') return 'Weekly summary';
  let origin = 'Manual';
  if (alert.scheduleId) origin = 'Scheduled';
  return alert.providerId + ' · ' + alert.capability + ' · ' + origin;
}

// Replies, drafts and mention pages are read and handled under Mentions.
const mentionsTriggers = ['outreach-needs-you', 'pitch-drafted', 'mention-live', 'mention-removed'];

export function opensMentions(trigger: string) {
  return mentionsTriggers.includes(trigger);
}
