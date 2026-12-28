import { randomBytes } from 'node:crypto';
import { Inject, Injectable } from '@nestjs/common';
import { eq } from 'drizzle-orm';
import { checkSiteOwnership, ownershipMetaTag, ownershipRecord } from '@ever-pinler/providers';
import { ResearchDatabase } from './database.js';
import { ResearchService } from './research.service.js';
import { projectOwnership } from './schema.js';

type OwnershipRow = typeof projectOwnership.$inferSelect;

function view(domain: string, row: OwnershipRow) {
  return {
    domain,
    token: row.token,
    record: { type: 'TXT', host: domain, value: ownershipRecord(row.token) },
    metaTag: ownershipMetaTag(row.token),
    verified: row.verifiedAt !== null,
    method: row.method,
    verifiedAt: row.verifiedAt,
    checkedAt: row.checkedAt,
    problems: row.problems,
  };
}

@Injectable()
export class ProjectOwnershipService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService) {}
  private get db() { return this.storage.db; }

  // The token is made the first time anyone asks, and never changes after.
  private async row(projectId: string) {
    const token = randomBytes(18).toString('base64url');
    await this.db.insert(projectOwnership).values({ projectId, token })
      .onConflictDoNothing({ target: projectOwnership.projectId });
    const [row] = await this.db.select().from(projectOwnership).where(eq(projectOwnership.projectId, projectId));
    return row!;
  }

  async read(tenant: string, projectId: string) {
    const project = await this.research.project(tenant, projectId);
    return view(project.domain, await this.row(projectId));
  }

  // Each check reads the record and the tag again, so taking them away ends the proof at the next check.
  async check(tenant: string, projectId: string) {
    const project = await this.research.project(tenant, projectId);
    const current = await this.row(projectId);
    const result = await checkSiteOwnership(project.domain, current.token);
    const checkedAt = new Date();
    let verifiedAt: Date | null = null;
    if (result.verified) verifiedAt = current.verifiedAt ?? checkedAt;
    const [saved] = await this.db.update(projectOwnership)
      .set({ method: result.method, verifiedAt, checkedAt, problems: result.problems })
      .where(eq(projectOwnership.projectId, projectId)).returning();
    return view(project.domain, saved!);
  }
}
