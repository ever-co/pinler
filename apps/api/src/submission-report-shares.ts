import { createHash, randomBytes } from 'node:crypto';
import { Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, eq, gt, sql } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import { ProductProfilesService, type ProductProfile } from './product-profiles.service.js';
import type { Page } from './research.service.js';
import { productProfiles } from './schema.js';
import { SubmissionsService } from './submissions.service.js';

const unavailable = 'Shared report is unavailable.';
const hourMs = 3_600_000;
const shareCredential = /^Bearer (pssr_[A-Za-z0-9_-]{43})$/;

function digest(token: string) {
  return createHash('sha256').update(token).digest('hex');
}

function shareView(row: Pick<ProductProfile, 'reportShareHash' | 'reportShareExpiresAt'>) {
  const expiresAt = row.reportShareExpiresAt;
  const issued = row.reportShareHash !== null;
  const current = expiresAt !== null && expiresAt.getTime() > Date.now();
  if (issued && current) return { shared: true, expiresAt };
  return { shared: false, expiresAt: null };
}

@Injectable()
export class SubmissionReportShares {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(SubmissionsService) private readonly submissions: SubmissionsService) {}
  private get db() { return this.storage.db; }

  private async profile(tenant: string, projectId: string) {
    const row = await this.profiles.find(tenant, projectId);
    if (!row) throw new NotFoundException('Save the product profile before sharing its report.');
    return row;
  }

  async status(tenant: string, projectId: string) {
    return shareView(await this.profile(tenant, projectId));
  }

  // Only a hash of the token is kept, so the link is shown once. A new link replaces the previous one at once.
  async share(tenant: string, projectId: string, hours: number) {
    await this.profile(tenant, projectId);
    const token = 'pssr_' + randomBytes(32).toString('base64url');
    const expiresAt = new Date(Date.now() + hours * hourMs);
    await this.db.update(productProfiles).set({ reportShareHash: digest(token), reportShareExpiresAt: expiresAt })
      .where(eq(productProfiles.projectId, projectId));
    return { token, expiresAt };
  }

  async revoke(tenant: string, projectId: string) {
    await this.profile(tenant, projectId);
    await this.db.update(productProfiles).set({ reportShareHash: null, reportShareExpiresAt: null })
      .where(eq(productProfiles.projectId, projectId));
    return { shared: false, expiresAt: null };
  }

  // Read by someone outside the workspace: only the product's public description, its site figures and the report lines.
  async shared(projectId: string, authorization: string | undefined, page: Page) {
    const token = shareCredential.exec(authorization ?? '')?.[1];
    if (!token) throw new NotFoundException(unavailable);
    const [profile] = await this.db.select().from(productProfiles).where(and(eq(productProfiles.projectId, projectId),
      eq(productProfiles.reportShareHash, digest(token)), gt(productProfiles.reportShareExpiresAt, sql`now()`)));
    if (!profile) throw new NotFoundException(unavailable);
    const entries = await this.submissions.reportRows(projectId, page);
    const ownSite = await this.submissions.ownSiteFigures(projectId, profile.websiteUrl);
    return { product: { name: profile.name, kind: profile.kind, summary: profile.summary },
      expiresAt: profile.reportShareExpiresAt, entries, ownSite };
  }
}
