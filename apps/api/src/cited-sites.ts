import { sql } from 'drizzle-orm';
import { answerMeasurements } from './answer-measurements.js';
import type { ResearchDatabase } from './database.js';

export const citationWindowDays = 90;

// How many times the project's AI answers cited each site in the window, counted per answer as the dashboard does.
export async function citedSites(db: ResearchDatabase['db'], projectId: string) {
  const since = new Date(Date.now() - citationWindowDays * 86400000).toISOString();
  const window = sql`measured_at >= ${since}::timestamptz and measured_at <= current_timestamp`;
  const rows = await db.select({ host: sql<string>`cited.host`, citations: sql<number>`cited.citations` })
    .from(sql`(with ${answerMeasurements(projectId, window, true)}
      select host, count(*)::int as citations from samples cross join lateral unnest(source_hosts) as source(host)
      group by host) cited`);
  const sites = new Map<string, number>();
  for (const row of rows) {
    const site = row.host.replace(/^www\./, '');
    sites.set(site, (sites.get(site) ?? 0) + row.citations);
  }
  return sites;
}
