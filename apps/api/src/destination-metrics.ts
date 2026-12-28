import { and, desc, eq, inArray, lte, sql } from 'drizzle-orm';
import type { ResearchDatabase } from './database.js';
import { runs, type Observation } from './schema.js';

export interface SiteReading {
  value: number;
  readAt: string;
  runId: string;
}

export interface SiteMetrics {
  referringDomains: SiteReading | null;
  monthlyVisits: SiteReading | null;
}

export interface ReadingWindow {
  until?: Date;
  projectSite?: string | null;
}

// A destination is measured with ordinary research runs: a backlinks summary for its authority and a domain overview for its reach.
export const measuredCapabilities = ['backlinks', 'domain'] as const;
type MeasuredCapability = typeof measuredCapabilities[number];

const metricOf: Record<MeasuredCapability, keyof SiteMetrics> = { backlinks: 'referringDomains', domain: 'monthlyVisits' };

function isMeasured(capability: string): capability is MeasuredCapability {
  return Object.hasOwn(metricOf, capability);
}

function isReading(capability: MeasuredCapability, observation: Observation) {
  if (capability === 'backlinks') return observation.kind === 'link-metric' && observation.details?.metric === 'referring_domains';
  return observation.kind === 'domain-metric' && observation.label === 'etv';
}

function readingFilters(projectId: string, until: Date | undefined) {
  const filters = [eq(runs.projectId, projectId), eq(runs.status, 'completed'), inArray(runs.capability, [...measuredCapabilities])];
  if (until) filters.push(lte(runs.createdAt, until));
  return filters;
}

// The run's target as typed: a bare host, an address or a host with a path. A run without one measured the project's own site.
export function targetSite(target: unknown) {
  if (typeof target !== 'string') return null;
  const trimmed = target.trim();
  if (!trimmed) return null;
  let address = trimmed;
  if (!trimmed.includes('://')) address = 'https://' + trimmed;
  try {
    return new URL(address).hostname.toLowerCase().replace(/^www\./, '');
  } catch {
    return null;
  }
}

function runSite(target: unknown, projectSite: string | null) {
  const blank = typeof target !== 'string' || !target.trim();
  if (blank) return projectSite;
  return targetSite(target);
}

// The newest completed reading of each metric for each of the given sites, with the day it was read. With `until`, as they
// stood then; with `projectSite`, runs typed without a target count for the project's own site.
export async function siteMetrics(db: ResearchDatabase['db'], projectId: string, sites: Set<string>, window: ReadingWindow = {}) {
  const metrics = new Map<string, SiteMetrics>();
  if (!sites.size) return metrics;
  const target = sql`lower(${runs.input} ->> 'target')`;
  const rows = await db.selectDistinctOn([runs.capability, target], { id: runs.id, capability: runs.capability, input: runs.input,
    observations: runs.observations, createdAt: runs.createdAt })
    .from(runs)
    .where(and(...readingFilters(projectId, window.until)))
    .orderBy(runs.capability, target, desc(runs.createdAt));
  const newestFirst = rows.sort((a, b) => b.createdAt.getTime() - a.createdAt.getTime());
  for (const row of newestFirst) {
    const site = runSite(row.input.target, window.projectSite ?? null);
    if (!site || !sites.has(site)) continue;
    const capability = row.capability;
    if (!isMeasured(capability)) continue;
    const entry = metrics.get(site) ?? { referringDomains: null, monthlyVisits: null };
    const metric = metricOf[capability];
    if (entry[metric]) continue;
    const reading = row.observations.find(observation => isReading(capability, observation));
    const value = reading?.value;
    if (typeof value !== 'number') continue;
    entry[metric] = { value, readAt: row.createdAt.toISOString().slice(0, 10), runId: row.id };
    metrics.set(site, entry);
  }
  return metrics;
}
