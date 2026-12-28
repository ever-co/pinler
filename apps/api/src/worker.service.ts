import { Inject, Injectable, Logger, type OnApplicationBootstrap, type BeforeApplicationShutdown } from '@nestjs/common';
import { and, asc, eq, lt, lte, sql } from 'drizzle-orm';
import { describeFailure } from '@ever-pinler/providers';
import { ResearchDatabase } from './database.js';
import { ProviderGateway } from './provider-gateway.js';
import { seriesFor } from './research.service.js';
import { actions, projects, runs, schedules, type Recommendation } from './schema.js';
import { UsageService } from './usage.service.js';

export function actionPlan(projectId: string, runId: string, recommendations: Recommendation[]) {
  return recommendations.map((item, ordinal) => ({
    projectId, runId, ordinal, title: item.title, reason: item.reason,
    evidence: item.evidence, priority: item.priority ?? 'medium' as const,
  }));
}

// A site audit holds no credentials and costs nothing, so the person may read why the site could not be audited.
// Vendor exceptions can contain credentials or request payloads; those expose only the local failure category.
function failureReason(providerId: string, cause: unknown) {
  if (providerId === 'page-audit') return 'The site could not be audited. ' + describeFailure(cause);
  return 'Collection failed. Check the provider configuration, inputs and account limits.';
}

@Injectable()
export class ResearchWorker implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly logger = new Logger(ResearchWorker.name);
  private timer?: NodeJS.Timeout;
  private pending?: Promise<void>;

  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProviderGateway) private readonly providers: ProviderGateway,
    @Inject(UsageService) private readonly usage: UsageService) {}

  onApplicationBootstrap() {
    this.timer = setInterval(() => this.wake(), 1000);
    this.timer.unref();
    this.wake();
  }
  async beforeApplicationShutdown() {
    if (this.timer) clearInterval(this.timer);
    await this.pending;
  }

  wake() {
    if (!this.pending) {
      this.pending = this.tick()
        .catch(() => this.logger.error('The research queue could not be serviced. It will be checked again.'))
        .finally(() => { this.pending = undefined; });
    }
  }

  private async tick() {
    const db = this.storage.db;
    // A crashed worker might already have issued a billable call. Never replay an ambiguous charge.
    await db.update(runs).set({ status: 'failed', completedAt: new Date(),
      error: 'Collection was interrupted. Check supplier usage before starting another run.' })
      .where(and(eq(runs.status, 'running'), lt(runs.startedAt, sql`now() - interval '1 hour'`)));
    await db.transaction(async tx => {
      const due = await tx.select({ schedule: schedules, project: projects }).from(schedules)
        .innerJoin(projects, eq(schedules.projectId, projects.id))
        .where(and(eq(schedules.enabled, true), lte(schedules.nextRunAt, sql`now()`)))
        .orderBy(asc(schedules.nextRunAt), asc(schedules.id)).limit(20)
        .for('update', { of: schedules, skipLocked: true });
      for (const { schedule, project } of due) {
        const requestKey = 'schedule:' + schedule.id + ':' + schedule.nextRunAt.toISOString();
        await tx.insert(runs).values({ projectId: project.id, scheduleId: schedule.id,
          providerId: schedule.providerId, capability: schedule.capability, input: schedule.input,
          series: seriesFor(project, schedule, this.providers.sampleFields(project.tenant, schedule)), requestKey
        }).onConflictDoNothing({ target: [runs.projectId, runs.requestKey] });
        // Collapse missed intervals into a single current measurement after an outage.
        const interval = schedule.intervalMinutes * 60000;
        const missed = Math.max(0, Date.now() - schedule.nextRunAt.getTime());
        const nextRunAt = new Date(schedule.nextRunAt.getTime() + (Math.floor(missed / interval) + 1) * interval);
        await tx.update(schedules).set({ nextRunAt }).where(eq(schedules.id, schedule.id));
      }
    });
    const job = await db.transaction(async tx => {
      const [row] = await tx.select({ run: runs, project: projects }).from(runs)
        .innerJoin(projects, eq(projects.id, runs.projectId)).where(eq(runs.status, 'queued'))
        .orderBy(asc(runs.createdAt), asc(runs.id)).limit(1).for('update', { of: runs, skipLocked: true });
      if (!row) return;
      const { tenant } = row.project;
      let error: string | undefined;
      let credentials: Record<string, string> | undefined;
      let units = 0;
      try {
        const preparation = await this.providers.assertAvailable(tenant, row.run, row.project, tx);
        credentials = preparation.credentials;
        units = preparation.plan.units;
      }
      catch { error = 'The research provider is unavailable or does not support this operation.'; }
      if (!error && units && !await this.usage.reserve(tx, tenant, units)) {
        error = 'The tenant monthly metered-run limit has been reached. No provider call was made.';
      }
      if (error) {
        await tx.update(runs).set({ status: 'failed', error, completedAt: new Date() }).where(eq(runs.id, row.run.id));
        return;
      }
      await tx.update(runs).set({ status: 'running', startedAt: new Date() }).where(eq(runs.id, row.run.id));
      return { ...row, credentials };
    });
    if (!job) return;
    const { project, run } = job;
    const claimed = and(eq(runs.id, run.id), eq(runs.status, 'running'));
    try {
      const result = await this.providers.collect(run, project, job.credentials);
      await db.transaction(async tx => {
        const [completed] = await tx.update(runs).set({ observations: result.observations,
          recommendations: result.recommendations, cost: result.cost ?? null, status: 'completed', completedAt: new Date() })
          .where(claimed).returning({ id: runs.id });
        if (!completed || !result.recommendations.length) return;
        await tx.insert(actions).values(actionPlan(run.projectId, run.id, result.recommendations));
      });
    } catch (cause) {
      await db.update(runs).set({ status: 'failed', completedAt: new Date(),
        error: failureReason(run.providerId, cause) }).where(claimed);
    }
  }
}
