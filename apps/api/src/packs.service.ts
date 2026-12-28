import { ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { watchId } from './watch-id.js';
import { and, eq, inArray } from 'drizzle-orm';
import { listProviders, loadResearchPacks, packMatchesProject, resolvePackCheck } from '@ever-pinler/providers';
import { ResearchDatabase } from './database.js';
import { ProviderGateway } from './provider-gateway.js';
import { ResearchService, stableJson } from './research.service.js';
import { projects, watchlist } from './schema.js';

@Injectable()
export class PacksService {
  private readonly packs = loadResearchPacks(listProviders());

  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ProviderGateway) private readonly providers: ProviderGateway) {}

  async list(tenant: string, projectId: string) {
    const project = await this.research.project(tenant, projectId);
    return this.packs.map(({ checks, ...pack }) => ({ ...pack, count: checks.length,
      compatible: packMatchesProject({ ...pack, checks }, project) }));
  }

  async read(tenant: string, projectId: string, packId: string, revision?: number) {
    return this.storage.db.transaction(async tx => {
      const [project] = await tx.select().from(projects)
        .where(and(eq(projects.id, projectId), eq(projects.tenant, tenant))).for('share');
      if (!project) throw new NotFoundException('Project not found.');
      const pack = this.packs.find(item => item.id === packId);
      if (!pack) throw new NotFoundException('Research pack not found.');
      const compatible = packMatchesProject(pack, project);
      if (revision !== undefined && (!compatible || revision !== pack.revision))
        throw new ConflictException(compatible ? 'Pack revision changed. Preview again.' : 'Pack locale differs from the project.');
      const rows = pack.checks.map(item => ({ id: watchId(projectId, 'pinler/pack/' + pack.id + '/' + item.id), projectId,
        ...resolvePackCheck(item, project) }));
      const created = revision === undefined ? [] : await tx.insert(watchlist).values(rows)
        .onConflictDoNothing({ target: watchlist.id }).returning({ id: watchlist.id });
      const saved = await tx.select().from(watchlist).where(and(eq(watchlist.projectId, projectId),
        inArray(watchlist.id, rows.map(row => row.id))));
      return { pack, compatible, rows, saved, created: created.length };
    }).then(async ({ pack, compatible, rows, saved, created }) => {
      const providers = await this.providers.list(tenant);
      const checks = rows.map(row => {
        const existing = saved.find(check => check.id === row.id);
        const provider = providers.find(item => item.id === row.providerId)!;
        const matches = existing && existing.name === row.name && existing.kind === row.kind &&
          existing.capability === row.capability && existing.providerId === row.providerId &&
          stableJson(existing.input) === stableJson(row.input);
        return { ...row, state: existing ? matches ? 'saved' : 'different' : 'new',
          providerName: provider.name, ready: provider.configured && provider.enabled,
          fieldLabels: Object.fromEntries(provider.operations[row.capability]!.fields
            .filter(field => Object.hasOwn(row.input, field.name)).map(field => [field.name, field.label])) };
      });
      return { ...pack, compatible, checks, created };
    });
  }
}
