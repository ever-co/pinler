import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, desc, eq, sql } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import type { ActionPatchDto, WatchItemDto } from './dto.js';
import { ProviderGateway } from './provider-gateway.js';
import { ResearchService, stableJson, type Page } from './research.service.js';
import { actions, runs, watchlist } from './schema.js';

@Injectable()
export class PlansService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ProviderGateway) private readonly providers: ProviderGateway) {}

  async saveWatch(tenant: string, projectId: string, input: WatchItemDto) {
    await this.research.project(tenant, projectId);
    const manifest = (await this.providers.list(tenant)).find(provider => provider.id === input.providerId);
    if (!manifest?.capabilities.includes(input.capability)) throw new BadRequestException('Unknown research operation.');
    const [item] = await this.storage.db.insert(watchlist).values({ projectId, providerId: input.providerId,
      capability: input.capability, input: input.input, kind: input.kind, name: input.name }).returning();
    return item!;
  }

  async watches(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    return this.storage.db.select().from(watchlist).where(eq(watchlist.projectId, projectId))
      .orderBy(desc(watchlist.createdAt), desc(watchlist.id)).limit(page.limit).offset(page.offset);
  }

  async watch(tenant: string, projectId: string, id: string) {
    await this.research.project(tenant, projectId);
    const [item] = await this.storage.db.select().from(watchlist).where(and(eq(watchlist.projectId, projectId),
      eq(watchlist.id, id)));
    if (!item) throw new NotFoundException('Watchlist item was not found.');
    return item;
  }

  async listActions(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    return this.storage.db.select().from(actions).where(eq(actions.projectId, projectId))
      .orderBy(asc(sql`case ${actions.priority} when 'high' then 0 when 'medium' then 1 else 2 end`),
        desc(actions.createdAt), asc(actions.ordinal), asc(actions.id)).limit(page.limit).offset(page.offset);
  }

  async updateAction(tenant: string, projectId: string, id: string, patch: ActionPatchDto) {
    await this.research.project(tenant, projectId);
    const updates = Object.fromEntries(Object.entries(patch).filter(([, value]) => value !== undefined));
    if (Object.keys(updates).length === 0) throw new BadRequestException('Provide at least one action update.');
    return this.storage.db.transaction(async tx => {
      const [action] = await tx.select().from(actions).where(and(eq(actions.projectId, projectId), eq(actions.id, id)))
        .for('update');
      if (!action) throw new NotFoundException('Action was not found.');
      const verificationRunId = patch.verificationRunId === undefined ? action.verificationRunId : patch.verificationRunId;
      if ((patch.status ?? action.status) === 'verified' && !verificationRunId) {
        throw new ConflictException('A later completed measurement is required to verify an action.');
      }
      if (verificationRunId && verificationRunId !== action.verificationRunId) {
        const [verification] = await tx.select().from(runs).where(and(eq(runs.projectId, projectId),
          eq(runs.id, verificationRunId)));
        if (!verification) throw new NotFoundException('Verification run was not found.');
        const [original] = await tx.select().from(runs).where(eq(runs.id, action.runId));
        if (verification.status !== 'completed' || verification.series !== original!.series
          || verification.id === action.runId || verification.createdAt <= original!.createdAt) {
          throw new ConflictException('Verification requires a later completed run with the same measurement settings.');
        }
        const sampleFields = this.providers.sampleFields(tenant, original!);
        if (sampleFields.some(field => Object.hasOwn(original!.input, field))) {
          const contentFields = sampleFields.filter(field => field !== 'observedAt');
          const changed = contentFields.some(field => stableJson(original!.input[field]) !== stableJson(verification.input[field]));
          const originalTime = original!.input.observedAt ? Date.parse(String(original!.input.observedAt)) : original!.createdAt.getTime();
          const laterCapture = Date.parse(String(verification.input.observedAt)) > originalTime;
          if (!changed && !laterCapture) {
            throw new ConflictException('Verification needs a fresh capture. Reprocessing the same saved evidence cannot verify a change.');
          }
        }
      }
      const [saved] = await tx.update(actions).set({ ...updates, updatedAt: new Date() }).where(eq(actions.id, action.id)).returning();
      return saved!;
    });
  }
}
