import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, eq } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import type { RankWatchDto } from './dto.js';
import { ProviderGateway } from './provider-gateway.js';
import { projects, runs, watchlist } from './schema.js';
import { watchId } from './watch-id.js';

@Injectable()
export class RankWatchService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProviderGateway) private readonly gateway: ProviderGateway) {}

  async prepare(tenant: string, projectId: string, runId: string, index: number) {
    const [row] = await this.storage.db.select({
      projectMarket: projects.market, language: projects.language, status: runs.status,
      sourceProvider: runs.providerId, input: runs.input, observations: runs.observations,
    }).from(runs).innerJoin(projects, eq(projects.id, runs.projectId))
      .where(and(eq(projects.tenant, tenant), eq(projects.id, projectId), eq(runs.id, runId)));
    if (!row) throw new NotFoundException('Source run was not found.');
    if (row.status !== 'completed') throw new ConflictException('The source run must be complete.');
    const observation = Array.isArray(row.observations) ? row.observations[index] : undefined;
    if (!observation) throw new NotFoundException('Source observation was not found.');
    const keyword = observation.label;
    if (!['keyword', 'keyword-suggestion'].includes(observation.kind) || typeof keyword !== 'string' ||
        !keyword.trim() || keyword.length > 700 || keyword !== keyword.trim() || /[\u0000-\u001f\u007f]/u.test(keyword))
      throw new BadRequestException('This observation has no trackable keyword.');

    const country = observation.details?.country ?? row.input?.country ?? row.projectMarket;
    if (typeof country !== 'string' || !/^[a-z]{2}$/i.test(country))
      throw new ConflictException('The recorded country cannot be used for rank tracking.');
    if (observation.details?.language != null && observation.details.language !== row.language)
      throw new ConflictException('The recorded language differs from the project language.');
    const rawLocation = row.input?.locationCode;
    const locationCode = rawLocation == null ? null : (
      typeof rawLocation === 'number' || typeof rawLocation === 'string' && /^\d+$/.test(rawLocation)
        ? Number(rawLocation) : NaN
    );
    if (locationCode !== null && (!Number.isSafeInteger(locationCode) || locationCode <= 0))
      throw new ConflictException('The discovery location code is invalid.');
    const market = country.toUpperCase();
    const providers = (await this.gateway.list(tenant)).flatMap(provider => {
      const operation = provider.operations.rank;
      if (!provider.configured || !provider.enabled || !operation) return [];
      const fields = operation.fields;
      const hasCountry = fields.some(field => field.name === 'country' && field.type === 'text');
      const hasLocation = fields.some(field => field.name === 'locationCode' && field.type === 'number');
      if (!fields.some(field => field.name === 'keyword' && field.type === 'text') ||
          (market !== row.projectMarket.toUpperCase() && !hasCountry) ||
          (locationCode !== null && (!hasLocation || provider.id !== row.sourceProvider))) return [];
      const device = fields.find(field => field.name === 'device' && field.type === 'select');
      const devices = device?.options ?? [];
      if (fields.some(field => field.required && !(
        field.name === 'keyword' || (field.name === 'country' && hasCountry) ||
        (field.name === 'locationCode' && hasLocation && locationCode !== null) ||
        (field.name === 'device' && devices.length)
      ))) return [];
      return [{ id: provider.id, name: provider.name, devices, countryInput: hasCountry }];
    });
    return { keyword, market, language: row.language, locationCode, providers };
  }

  async save(tenant: string, projectId: string, runId: string, index: number, selection: RankWatchDto) {
    const draft = await this.prepare(tenant, projectId, runId, index);
    const provider = draft.providers.find(item => item.id === selection.providerId);
    if (!provider) throw new ConflictException('Select a configured rank provider that supports this location.');
    if (provider.devices.length ? !provider.devices.includes(selection.device ?? '') : selection.device !== undefined)
      throw new BadRequestException('Select an available device.');
    const input = { keyword: draft.keyword, ...(selection.device ? { device: selection.device } : {}),
      ...(provider.countryInput ? { country: draft.market } : {}),
      ...(draft.locationCode !== null ? { locationCode: draft.locationCode } : {}) };
    const id = watchId(projectId, 'pinler/discovery/' + JSON.stringify([runId, index, provider.id, selection.device ?? null]));
    const [saved] = await this.storage.db.insert(watchlist).values({ id, projectId, providerId: provider.id,
      name: draft.keyword, kind: 'keyword', capability: 'rank', input, sourceRunId: runId, sourceObservation: index,
    }).onConflictDoNothing({ target: watchlist.id }).returning();
    if (saved) return saved;
    const [existing] = await this.storage.db.select().from(watchlist).where(and(eq(watchlist.id, id), eq(watchlist.projectId, projectId)));
    return existing!;
  }
}
