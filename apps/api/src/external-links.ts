import { domainToASCII } from 'node:url';
import { eq } from 'drizzle-orm';
import { matchesHost } from '@ever-pinler/providers';
import type { ResearchDatabase } from './database.js';
import { contentSettings, projects } from './schema.js';

type Reader = Pick<ResearchDatabase['db'], 'select'>;
export interface LinkChoice { nofollowExternalLinks: boolean; followedDomains: string[] }

// Links to the project's own site and to the sites the team chose stay followed. Until the team turns the choice
// on, every link keeps its default rel.
export function nofollowRule(choice: LinkChoice, domain: string) {
  if (!choice.nofollowExternalLinks) return undefined;
  const followed = [domain, ...choice.followedDomains].map(asciiDomain);
  return (url: URL) => !followed.some(entry => matchesHost(url.hostname, entry));
}

// A link's host arrives in its ASCII form, so a domain written with other letters is compared in that form too.
function asciiDomain(domain: string) {
  return domainToASCII(domain) || domain;
}

export async function projectNofollowRule(db: Reader, projectId: string) {
  const [row] = await db.select({ domain: projects.domain, choice: contentSettings }).from(projects)
    .leftJoin(contentSettings, eq(contentSettings.projectId, projects.id)).where(eq(projects.id, projectId));
  if (!row?.choice) return undefined;
  return nofollowRule(row.choice, row.domain);
}
