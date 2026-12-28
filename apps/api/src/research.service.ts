import { createHash } from 'node:crypto';
import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, inArray, isNotNull } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import type { ProjectDto, RunDto, ScheduleDto } from './dto.js';
import { ProviderGateway } from './provider-gateway.js';
import { AnonymousWorkspaces } from './anonymous-workspaces.js';
import { briefs, estimates, projects, runs, schedules, type HistoricalCost } from './schema.js';

type RunRow = typeof runs.$inferSelect;
type Project = typeof projects.$inferSelect;

export function stableJson(value: unknown) {
  // PostgreSQL jsonb may reorder object keys. Arrays, including prompt sequences, retain their order.
  return JSON.stringify(value, (_key, item: unknown) => {
    if (item && typeof item === 'object' && !Array.isArray(item)) {
      const object = item as Record<string, unknown>;
      return Object.fromEntries(Object.keys(object).sort().map(key => [key, object[key]]));
    }
    return item;
  });
}

export function seriesFor(project: Project, request: RunDto, sampleFields: string[]) {
  const selector = Object.fromEntries(Object.entries(request.input).filter(([field]) => !sampleFields.includes(field)));
  // Imported snapshots have their own collection method, distinct from a live URL crawl.
  const sampleShape = sampleFields.filter(field => Object.hasOwn(request.input, field)).length > 0;
  const identity = [project.domain, project.market, project.language, request.providerId,
    request.capability, sampleShape, selector];
  return createHash('sha256').update(stableJson(identity)).digest('hex');
}

export function publicRun(row: RunRow) {
  const { requestKey: _, ...run } = row;
  return run;
}
export type Page = { limit: number; offset: number };
export function pageFrom(limit?: string, offset?: string): Page {
  const number = (value: unknown, fallback: number, min: number, max: number) => {
    if (value === undefined) return fallback;
    if (typeof value !== 'string' || !/^\d+$/.test(value)) throw new BadRequestException('Invalid page parameter.');
    const result = Number(value);
    if (!Number.isSafeInteger(result) || result < min || result > max) {
      throw new BadRequestException('Page parameter outside supported range.');
    }
    return result;
  };
  return { limit: number(limit, 50, 1, 200), offset: number(offset, 0, 0, 2147483647) };
}

export function scheduleRow(projectId: string, request: ScheduleDto) {
  return { projectId, providerId: request.providerId, capability: request.capability, input: request.input,
    intervalMinutes: request.intervalMinutes, nextRunAt: new Date(Date.now() + request.intervalMinutes * 60000) };
}

@Injectable()
export class ResearchService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProviderGateway) private readonly providers: ProviderGateway,
    @Inject(AnonymousWorkspaces) private readonly visitors: AnonymousWorkspaces) {}
  private get db() { return this.storage.db; }

  async create(tenant: string, input: ProjectDto) {
    await this.visitors.assertProjectAllowed(tenant);
    const [row] = await this.db.insert(projects).values({
      tenant, name: input.name, domain: input.domain, market: input.market ?? 'US', language: input.language ?? 'en',
    }).returning();
    const { tenant: _, ...project } = row!;
    return project;
  }

  async list(tenant: string, page: Page) {
    const rows = await this.db.select().from(projects).where(eq(projects.tenant, tenant))
      .orderBy(desc(projects.createdAt), desc(projects.id)).limit(page.limit).offset(page.offset);
    return rows.map(({ tenant: _, ...project }) => project);
  }

  async project(tenant: string, id: string) {
    const [row] = await this.db.select().from(projects).where(and(eq(projects.id, id), eq(projects.tenant, tenant)));
    if (!row) throw new NotFoundException('Project was not found.');
    return row;
  }

  async collect(tenant: string, projectId: string, request: RunDto, requestKey: string | null) {
    const project = await this.project(tenant, projectId);
    const series = seriesFor(project, request, this.providers.sampleFields(tenant, request));
    const replay = async () => {
      if (!requestKey) return undefined;
      const [row] = await this.db.select().from(runs).where(and(eq(runs.projectId, projectId),
        eq(runs.requestKey, requestKey)));
      if (row && (row.providerId !== request.providerId || row.capability !== request.capability
        || stableJson(row.input) !== stableJson(request.input))) {
        throw new ConflictException('This idempotency key belongs to another request.');
      }
      return row;
    };
    const existing = await replay();
    if (existing) return publicRun(existing);
    await this.providers.assertAvailable(tenant, request, project);
    await this.visitors.assertRunAllowed(tenant, request.input);
    const [saved] = await this.db.insert(runs).values({
      projectId, providerId: request.providerId, capability: request.capability, input: request.input, series, requestKey,
    }).onConflictDoNothing({ target: [runs.projectId, runs.requestKey] }).returning();
    return publicRun(saved ?? (await replay())!);
  }

  async getRun(tenant: string, projectId: string, runId: string) {
    await this.project(tenant, projectId);
    const [row] = await this.db.select().from(runs).where(and(eq(runs.projectId, projectId), eq(runs.id, runId)));
    if (!row) throw new NotFoundException('Run was not found.');
    return publicRun(row);
  }

  async history(tenant: string, projectId: string, page: Page, series?: string) {
    await this.project(tenant, projectId);
    if (series && !/^[a-f0-9]{64}$/.test(series)) throw new BadRequestException('Invalid series.');
    const rows = await this.db.select().from(runs).where(and(eq(runs.projectId, projectId),
      series ? eq(runs.series, series) : undefined)).orderBy(desc(runs.createdAt), desc(runs.id))
      .limit(page.limit).offset(page.offset);
    return rows.map(publicRun);
  }

  async addBrief(tenant: string, projectId: string, runId: string) {
    const project = await this.project(tenant, projectId);
    const run = await this.getRun(tenant, projectId, runId);
    if (run.status !== 'completed') throw new ConflictException('A completed research run is required.');
    const [saved] = await this.db.insert(briefs).values({ projectId, runId,
      title: project.name + ' · ' + run.capability + ' research brief' })
      .onConflictDoNothing({ target: briefs.runId }).returning();
    const brief = saved ?? (await this.db.select().from(briefs).where(eq(briefs.runId, runId)))[0]!;
    return { ...brief, recommendations: run.recommendations, observations: run.observations };
  }

  async estimate(tenant: string, projectId: string, request: RunDto) {
    const project = await this.project(tenant, projectId);
    const manifest = (await this.providers.list(tenant)).find(p => p.id === request.providerId);
    if (!manifest?.capabilities.includes(request.capability)) throw new BadRequestException('Unknown research operation.');
    const series = seriesFor(project, request, this.providers.sampleFields(tenant, request));
    const history = await this.db.select({ cost: runs.cost }).from(runs).where(and(eq(runs.projectId, projectId),
      eq(runs.series, series), eq(runs.status, 'completed'), isNotNull(runs.cost)))
      .orderBy(desc(runs.completedAt), desc(runs.id)).limit(20);
    const samples = history.flatMap(({ cost }) => cost && Number.isFinite(cost.amount) && cost.amount >= 0 ? [cost] : []);
    let cost: HistoricalCost | null = null;
    if (samples.length && samples.every(item => item.currency === samples[0]!.currency)) {
      const amounts = samples.map(item => item.amount);
      cost = { currency: samples[0]!.currency, samples: samples.length, minimum: Math.min(...amounts),
        maximum: Math.max(...amounts), mean: amounts.reduce((a,b) => a+b, 0) / amounts.length };
    }
    const { meteredRuns, plannedCalls } = this.providers.plan(request, project);
    const [result] = await this.db.insert(estimates).values({ projectId, providerId: request.providerId,
      capability: request.capability, series, meteredRuns, plannedCalls, cost }).returning();
    return result!;
  }

  async listEstimates(tenant: string, projectId: string, page: Page) {
    await this.project(tenant, projectId);
    return this.db.select().from(estimates).where(eq(estimates.projectId, projectId))
      .orderBy(desc(estimates.createdAt), desc(estimates.id)).limit(page.limit).offset(page.offset);
  }

  async listBriefs(tenant: string, projectId: string, page: Page) {
    await this.project(tenant, projectId);
    const rows = await this.db.select({ brief: briefs, recommendations: runs.recommendations,
      observations: runs.observations }).from(briefs).innerJoin(runs, eq(briefs.runId, runs.id))
      .where(eq(briefs.projectId, projectId)).orderBy(desc(briefs.createdAt), desc(briefs.id))
      .limit(page.limit).offset(page.offset);
    return rows.map(({ brief, recommendations, observations }) => ({ ...brief, recommendations, observations }));
  }

  async schedule(tenant: string, projectId: string, request: ScheduleDto) {
    const project = await this.project(tenant, projectId);
    await this.providers.assertAvailable(tenant, request, project);
    if (this.providers.sampleFields(tenant, request).some(field => Object.hasOwn(request.input, field))) {
      throw new BadRequestException('Schedule a live measurement. An imported snapshot can only be measured on demand.');
    }
    const [saved] = await this.db.insert(schedules).values(scheduleRow(projectId, request)).returning();
    return saved;
  }

  async listSchedules(tenant: string, projectId: string, page: Page) {
    await this.project(tenant, projectId);
    return this.db.select().from(schedules).where(eq(schedules.projectId, projectId))
      .orderBy(desc(schedules.createdAt), desc(schedules.id)).limit(page.limit).offset(page.offset);
  }

  async toggleSchedule(tenant: string, projectId: string, id: string, enabled: boolean) {
    await this.project(tenant, projectId);
    const [saved] = await this.db.update(schedules).set({ enabled })
      .where(and(eq(schedules.projectId, projectId), eq(schedules.id, id))).returning();
    if (!saved) throw new NotFoundException('Schedule was not found.');
    return saved;
  }

  async compare(tenant: string, projectId: string, runId: string, baselineId: string) {
    await this.project(tenant, projectId);
    if (runId === baselineId) throw new BadRequestException('Choose two different completed runs.');
    const pair = await this.db.select().from(runs).where(and(eq(runs.projectId, projectId), inArray(runs.id, [runId, baselineId])));
    const current = pair.find(r => r.id === runId);
    const baseline = pair.find(r => r.id === baselineId);
    if (!current || !baseline) throw new NotFoundException('Run was not found.');
    if (current.status !== 'completed' || baseline.status !== 'completed' || current.series !== baseline.series) {
      throw new ConflictException('Comparisons require completed measurements of the same series.');
    }
    // Return indexed observations independently: duplicated labels and URLs can be legitimate observations.
    return { series: current.series, current: publicRun(current), baseline: publicRun(baseline) };
  }
}
