import { and, desc, eq, inArray, sql } from 'drizzle-orm';
import type { ResearchDatabase } from './database.js';
import { bareHost } from './prospects.js';
import { runs, type Observation } from './schema.js';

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

type MeasurementRow = Pick<typeof runs.$inferSelect, 'id' | 'providerId' | 'observations' | 'completedAt' | 'createdAt'>;

// The supplier measures the host it was sent, without www, so the project's own site is read under that same name.
export function projectSite(domain: string) {
  const address = domain.includes('://') ? domain : 'https://' + domain;
  try {
    return bareHost(new URL(address).hostname);
  } catch {
    return null;
  }
}

function linkMetric(observations: Observation[], site: string, metric: string) {
  return observations.find(observation => {
    const details = observation.details;
    const isLinkMetric = observation.kind === 'link-metric';
    return isLinkMetric && details?.target === site && details.metric === metric;
  });
}

function numberOf(observation: Observation | undefined) {
  const value = observation?.value;
  if (typeof value !== 'number' || !Number.isFinite(value)) return null;
  return value;
}

function scaleOf(observation: Observation | undefined): [number, number] | null {
  const scale = observation?.details?.scale;
  if (!Array.isArray(scale) || scale.length !== 2) return null;
  const [lowest, highest] = scale;
  if (typeof lowest !== 'number' || typeof highest !== 'number') return null;
  return [lowest, highest];
}

function reading(row: MeasurementRow, site: string): AuthorityReading {
  const rank = linkMetric(row.observations, site, 'rank');
  const rankScale = scaleOf(rank);
  // A score is only readable against its scale, so a rank stored without one is not reported.
  let score: number | null = null;
  if (rankScale) score = numberOf(rank);
  const measuredAt = row.completedAt ?? row.createdAt;
  return {
    runId: row.id,
    providerId: row.providerId,
    measuredAt: measuredAt.toISOString(),
    rank: score,
    rankScale: score === null ? null : rankScale,
    referringDomains: numberOf(linkMetric(row.observations, site, 'referring_domains')),
  };
}

function difference(current: number | null, earlier: number | null) {
  if (current === null || earlier === null) return null;
  return current - earlier;
}

function sameScale(current: AuthorityReading, earlier: AuthorityReading) {
  const currentScale = current.rankScale;
  const earlierScale = earlier.rankScale;
  if (!currentScale || !earlierScale) return false;
  return currentScale[0] === earlierScale[0] && currentScale[1] === earlierScale[1];
}

function changeBetween(latest: AuthorityReading, previous: AuthorityReading): AuthorityChange {
  let rank: number | null = null;
  if (sameScale(latest, previous)) rank = difference(latest.rank, previous.rank);
  return { rank, referringDomains: difference(latest.referringDomains, previous.referringDomains) };
}

// The newest backlink index measurement of the project's own site, whatever the reporting window, and the one before it from
// the same supplier: two suppliers rank on their own indexes, so only their own readings compare.
export async function readSiteAuthority(db: ResearchDatabase['db'], projectId: string, domain: string): Promise<SiteAuthority | null> {
  const site = projectSite(domain);
  if (!site) return null;
  const evidence = JSON.stringify([{ kind: 'link-metric', details: { scope: 'backlink-index', target: site } }]);
  const measured = and(eq(runs.projectId, projectId), eq(runs.status, 'completed'),
    sql`${runs.observations} @> ${evidence}::jsonb`);
  const newestFirst = [desc(sql`coalesce(${runs.completedAt}, ${runs.createdAt})`), desc(runs.id)];
  const newestSupplier = db.select({ providerId: runs.providerId }).from(runs).where(measured)
    .orderBy(...newestFirst).limit(1);
  const rows = await db.select({ id: runs.id, providerId: runs.providerId, observations: runs.observations,
    completedAt: runs.completedAt, createdAt: runs.createdAt }).from(runs)
    .where(and(measured, inArray(runs.providerId, newestSupplier))).orderBy(...newestFirst).limit(2);
  const [newest, before] = rows;
  if (!newest) return null;
  const latest = reading(newest, site);
  if (!before) return { site, latest, previous: null, change: null };
  const previous = reading(before, site);
  return { site, latest, previous, change: changeBetween(latest, previous) };
}
