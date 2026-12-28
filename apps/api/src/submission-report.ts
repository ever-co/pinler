import type { SubmissionState } from './schema.js';

export interface ReportEvent {
  kind: string;
  state: SubmissionState;
  createdAt: Date;
  detail?: Record<string, unknown>;
}

export interface ReportEntry {
  id: string;
  destinationId: string;
  state: SubmissionState;
  route: string | null;
  receipt: { kind: string; url: string } | null;
  createdAt: Date;
  lastCheckedAt: Date | null;
}

export interface ReportDestination {
  name: string;
  kind: string;
  method: string;
}

// When the entry was first sent, and since when it has been in its current state. Events come oldest first.
export function timeline(state: SubmissionState, events: ReportEvent[]) {
  let sentAt: Date | null = null;
  let stateSince: Date | null = null;
  let previous: SubmissionState | null = null;
  for (const event of events) {
    const firstSend = event.kind === 'sent' && sentAt === null;
    if (firstSend) sentAt = event.createdAt;
    if (event.state !== previous) stateSince = event.createdAt;
    previous = event.state;
  }
  if (previous !== state) stateSince = null;
  return { sentAt, stateSince };
}

export interface ListingLinkFact {
  found: boolean;
  href: string | null;
  rel: string[];
  followed: boolean;
}

const readingKinds = ['checked', 'linked'];
// Search engines may skip a link marked with one of these rel words.
const unfollowedWords = ['nofollow', 'ugc', 'sponsored'];

// The detail of the last listing check that recorded the wanted reading. Events come oldest first.
function lastReading(events: ReportEvent[], recorded: (detail: Record<string, unknown>) => boolean) {
  let reading: Record<string, unknown> | null = null;
  for (const event of events) {
    const detail = event.detail;
    if (!detail) continue;
    if (!readingKinds.includes(event.kind)) continue;
    if (recorded(detail)) reading = detail;
  }
  return reading;
}

function linkFact(value: unknown): ListingLinkFact | null {
  if (value === null) return { found: false, href: null, rel: [], followed: false };
  if (!value || typeof value !== 'object') return null;
  const { href, rel } = value as { href?: unknown; rel?: unknown };
  if (typeof href !== 'string') return null;
  if (!Array.isArray(rel)) return null;
  const words = rel.filter((word): word is string => typeof word === 'string');
  const followed = !words.some(word => unfollowedWords.includes(word));
  return { found: true, href, rel: words, followed };
}

// What the last check of a live listing read on its page: the link to the product, and whether search engines may
// index the page. Null while the entry is not listed, or when no check read it.
export function listingFacts(state: SubmissionState, events: ReportEvent[]) {
  if (state !== 'listed') return { link: null, indexable: null };
  const linkReading = lastReading(events, detail => 'link' in detail);
  const indexReading = lastReading(events, detail => typeof detail.indexable === 'boolean');
  const link = linkFact(linkReading?.link);
  let indexable: boolean | null = null;
  if (indexReading) indexable = indexReading.indexable as boolean;
  return { link, indexable };
}

// One line of the results report: where the entry went, where it stands and since when.
export function reportRow(entry: ReportEntry, events: ReportEvent[], destination: ReportDestination | null) {
  const { sentAt, stateSince } = timeline(entry.state, events);
  const { link, indexable } = listingFacts(entry.state, events);
  return {
    submissionId: entry.id, destinationId: entry.destinationId, destination: destination?.name ?? null,
    destinationKind: destination?.kind ?? null, method: destination?.method ?? null, state: entry.state, route: entry.route,
    address: entry.receipt?.url ?? null, preparedAt: entry.createdAt, sentAt, stateSince, lastCheckedAt: entry.lastCheckedAt,
    link, indexable,
  };
}
