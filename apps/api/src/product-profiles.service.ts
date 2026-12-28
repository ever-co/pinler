import { ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, eq } from 'drizzle-orm';
import { githubRepository } from '@ever-pinler/destinations';
import { ResearchDatabase } from './database.js';
import type { ProductProfileDto } from './dto.js';
import { GitHubReader } from './github-reader.js';
import { productAddresses } from './listing-reader.js';
import { ResearchService } from './research.service.js';
import { productProfiles } from './schema.js';

export type ProductProfile = typeof productProfiles.$inferSelect;
// The report link's token hash and expiry and the badge's id are never part of the profile a client reads.
export function profileView(row: ProductProfile) {
  const { reportShareHash: _hash, reportShareExpiresAt: _expires, listingBadgeId: _badge, listingBadgeCreatedAt: _since,
    ...profile } = row;
  return profile;
}

const contentFields = ['name', 'kind', 'summary', 'description', 'websiteUrl', 'repositoryUrl', 'license', 'pricing',
  'openSource', 'categories'] as const;

function normalized(input: ProductProfileDto) {
  return {
    name: input.name, kind: input.kind, summary: input.summary, description: input.description,
    websiteUrl: input.websiteUrl ?? null, repositoryUrl: input.repositoryUrl?.replace(/\/+$/, '') ?? null,
    license: input.license ?? null, pricing: input.pricing, openSource: input.openSource, categories: input.categories ?? [],
  };
}

@Injectable()
export class ProductProfilesService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(GitHubReader) private readonly github: GitHubReader) {}

  async find(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.storage.db.select().from(productProfiles).where(eq(productProfiles.projectId, projectId));
    return row;
  }

  async read(tenant: string, projectId: string) {
    const row = await this.find(tenant, projectId);
    if (!row) throw new NotFoundException('This project has no product profile yet.');
    return row;
  }

  // The words a listing page shows when it lists the product: its name, its website and its repository.
  async listingTerms(projectId: string) {
    const [profile] = await this.storage.db.select().from(productProfiles).where(eq(productProfiles.projectId, projectId));
    if (!profile) throw new ConflictException('This project has no product profile yet.');
    const addresses = productAddresses(profile);
    const terms = [profile.name, ...addresses];
    return { name: profile.name, terms, addresses };
  }

  // Every change to what a destination would show raises the revision, so a submission records what it was built from.
  async save(tenant: string, projectId: string, input: ProductProfileDto) {
    await this.research.project(tenant, projectId);
    const values = normalized(input);
    return this.storage.db.transaction(async tx => {
      const locked = () => tx.select().from(productProfiles).where(eq(productProfiles.projectId, projectId)).for('update');
      let [current] = await locked();
      if (!current) {
        // Two first saves can race. The second one then updates the row the first one created.
        const [created] = await tx.insert(productProfiles).values({ projectId, ...values }).onConflictDoNothing().returning();
        if (created) return created;
        [current] = await locked();
      }
      if (!current) throw new ConflictException('The profile changed while it was saved. Save it again.');
      const changed = contentFields.some(field => JSON.stringify(current[field]) !== JSON.stringify(values[field]));
      if (!changed) return current;
      const repositoryChanged = current.repositoryUrl !== values.repositoryUrl;
      const facts = repositoryChanged ? { facts: null, factsReadAt: null } : {};
      const [saved] = await tx.update(productProfiles).set({ ...values, ...facts, revision: current.revision + 1,
        updatedAt: new Date() }).where(eq(productProfiles.projectId, projectId)).returning();
      return saved!;
    });
  }

  async refreshFacts(tenant: string, projectId: string) {
    const profile = await this.read(tenant, projectId);
    const repositoryUrl = profile.repositoryUrl;
    const repository = githubRepository(repositoryUrl);
    if (!repository || !repositoryUrl) throw new ConflictException('Add a GitHub repository to the profile before reading its facts.');
    const facts = await this.github.facts(repository.owner + '/' + repository.repo);
    if (!facts) throw new NotFoundException('GitHub has no public repository at ' + profile.repositoryUrl + '.');
    // The repository may have changed while GitHub answered. Facts are kept only for the repository they describe.
    const sameRepository = eq(productProfiles.repositoryUrl, repositoryUrl);
    const [saved] = await this.storage.db.update(productProfiles).set({ facts, factsReadAt: new Date() })
      .where(and(eq(productProfiles.projectId, projectId), sameRepository)).returning();
    if (!saved) throw new ConflictException('The repository changed while its facts were read. Read them again.');
    return saved;
  }
}
