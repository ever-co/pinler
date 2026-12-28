import { randomBytes } from 'node:crypto';
import { Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, count, eq } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import { listingBadgeImage } from './listing-badge-image.js';
import { ProductProfilesService, type ProductProfile } from './product-profiles.service.js';
import type { Page } from './research.service.js';
import { productProfiles, submissions } from './schema.js';
import { SubmissionsService } from './submissions.service.js';

const unavailable = 'Listing badge is unavailable.';
const badgeIdFormat = /^plb_[A-Za-z0-9_-]{22}$/;

type ReportLine = Awaited<ReturnType<SubmissionsService['reportRows']>>[number];

function badgeView(row: Pick<ProductProfile, 'listingBadgeId' | 'listingBadgeCreatedAt'>) {
  if (!row.listingBadgeId) return { enabled: false, badgeId: null, createdAt: null };
  return { enabled: true, badgeId: row.listingBadgeId, createdAt: row.listingBadgeCreatedAt };
}

// What a stranger may see of a live listing: where it is and when Pinler last saw it.
function evidenceLine(line: ReportLine) {
  return { destination: line.destination, destinationKind: line.destinationKind, address: line.address,
    listedSince: line.stateSince, lastCheckedAt: line.lastCheckedAt };
}

@Injectable()
export class ListingBadges {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(SubmissionsService) private readonly submissions: SubmissionsService) {}
  private get db() { return this.storage.db; }

  private async profile(tenant: string, projectId: string) {
    const row = await this.profiles.find(tenant, projectId);
    if (!row) throw new NotFoundException('Save the product profile before turning on its badge.');
    return row;
  }

  async status(tenant: string, projectId: string) {
    return badgeView(await this.profile(tenant, projectId));
  }

  // A new id replaces the previous one at once, so an old README image stops answering.
  async enable(tenant: string, projectId: string) {
    await this.profile(tenant, projectId);
    const badgeId = 'plb_' + randomBytes(16).toString('base64url');
    const createdAt = new Date();
    await this.db.update(productProfiles).set({ listingBadgeId: badgeId, listingBadgeCreatedAt: createdAt })
      .where(eq(productProfiles.projectId, projectId));
    return { enabled: true, badgeId, createdAt };
  }

  async disable(tenant: string, projectId: string) {
    await this.profile(tenant, projectId);
    await this.db.update(productProfiles).set({ listingBadgeId: null, listingBadgeCreatedAt: null })
      .where(eq(productProfiles.projectId, projectId));
    return { enabled: false, badgeId: null, createdAt: null };
  }

  private async badgeProfile(badgeId: string) {
    if (!badgeIdFormat.test(badgeId)) throw new NotFoundException(unavailable);
    const [row] = await this.db.select().from(productProfiles).where(eq(productProfiles.listingBadgeId, badgeId));
    if (!row) throw new NotFoundException(unavailable);
    return row;
  }

  private async listedCount(projectId: string) {
    const [row] = await this.db.select({ total: count() }).from(submissions)
      .where(and(eq(submissions.projectId, projectId), eq(submissions.state, 'listed')));
    return Number(row?.total ?? 0);
  }

  // Read by anyone the badge reaches: the product's public description and its live listings, nothing else.
  async evidence(badgeId: string, page: Page) {
    const profile = await this.badgeProfile(badgeId);
    const listed = await this.listedCount(profile.projectId);
    const lines = await this.submissions.reportRows(profile.projectId, page, 'listed');
    return { product: { name: profile.name, kind: profile.kind, summary: profile.summary }, listed,
      entries: lines.map(evidenceLine) };
  }

  async image(badgeId: string) {
    const profile = await this.badgeProfile(badgeId);
    return listingBadgeImage(await this.listedCount(profile.projectId));
  }
}
