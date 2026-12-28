export interface AuthorityReading {
  runId: string;
  providerId: string;
  measuredAt: string;
  rank: number | null;
  rankScale: [number, number] | null;
  referringDomains: number | null;
}

export interface AuthorityChange {
  rank: number | null;
  referringDomains: number | null;
}

export interface SiteAuthority {
  site: string;
  latest: AuthorityReading;
  previous: AuthorityReading | null;
  change: AuthorityChange | null;
}

const notReported = 'Not reported';
const noComparison = '—';

export function rankText(reading: AuthorityReading) {
  if (reading.rank === null) return notReported;
  if (!reading.rankScale) return notReported;
  return reading.rank + ' / ' + reading.rankScale[1];
}

export function countText(value: number | null) {
  if (value === null) return notReported;
  return String(value);
}

// A change exists only between two readings of the same supplier; a missing one is shown as a dash.
export function changeText(value: number | null | undefined) {
  if (value === null) return noComparison;
  if (value === undefined) return noComparison;
  if (value > 0) return '+' + value;
  return String(value);
}

// The supplier's name comes from the workspace's provider list; its id stands in until that list loads.
export function measuredLine(authority: SiteAuthority, supplier = authority.latest.providerId) {
  const day = authority.latest.measuredAt.slice(0, 10);
  return authority.site + ', measured on ' + day + ' by ' + supplier + '.';
}
