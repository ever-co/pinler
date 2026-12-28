import { randomUUID } from 'node:crypto';
import {
  Inject,
  Injectable,
  Logger,
  type OnApplicationBootstrap,
  type BeforeApplicationShutdown,
} from '@nestjs/common';
import { and, asc, desc, eq, inArray, lt, lte, sql } from 'drizzle-orm';
import type { ResearchAlertEvent, ResearchAlertSink } from '@ever-pinler/plugin-sdk';
import { AlertSinks, inboxId } from './alert-sinks.js';
import { ResearchDatabase } from './database.js';
import { listingCheck } from './listing-checks.js';
import { outreachReply, pitchDraft, placementCheck } from './outreach-notices.js';
import { submissionDigest, weeklyTrigger } from './submission-digest.js';
import { alertJobs, alertRules, projects, researchAlerts, runs, type Observation } from './schema.js';

function position(observations: Observation[]) {
  const ranks = observations.filter((o) => o.kind === 'rank');
  if (ranks.length !== 1) return;
  const { value, details } = ranks[0];
  if (
    typeof value !== 'number' ||
    !Number.isSafeInteger(value) ||
    value < 1 ||
    value > 2147483647 ||
    !details
  )
    return;
  const { observedAt, market, country, language, device, supplierSearchId } = details;
  if (![market, language, device].every((v) => typeof v === 'string' && v.trim())) return;
  if (typeof observedAt !== 'string' || !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)$/.test(observedAt)) return;
  const date = new Date(observedAt);
  if (!Number.isFinite(date.getTime())) return;
  return {
    value,
    date,
    supplierSearchId,
    context: JSON.stringify([market, country ?? null, language, device]),
  };
}
async function deliverWithinDeadline(sink: ResearchAlertSink, event: ResearchAlertEvent) {
  const signal = AbortSignal.timeout(10_000);
  const timeout = new Promise<never>((_, reject) =>
    signal.addEventListener('abort', () => reject(signal.reason), { once: true }),
  );
  await Promise.race([sink.deliver(Object.freeze(event), { signal }), timeout]);
}

@Injectable()
export class AlertWorker implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly logger = new Logger(AlertWorker.name);
  private timer?: NodeJS.Timeout;
  private pending?: Promise<void>;
  constructor(
    @Inject(ResearchDatabase) private readonly store: ResearchDatabase,
    @Inject(AlertSinks) private readonly sinks: AlertSinks,
  ) {}

  onApplicationBootstrap() {
    this.timer = setInterval(() => this.wake(), 2_000);
    this.timer.unref();
    void this.wake();
  }
  async beforeApplicationShutdown() {
    clearInterval(this.timer);
    await this.pending;
  }
  wake() {
    if (!this.pending)
      this.pending = this.drain()
        .catch(() => this.logger.error('The alert queue could not be serviced.'))
        .finally(() => {
          this.pending = undefined;
        });
    return this.pending;
  }
  private async drain() {
    for (let i = 0; i < 20; i++) {
      if (!(await this.evaluate())) break;
    }
    for (let i = 0; i < 10; i++) {
      if (!(await this.deliver())) break;
    }
  }
  private evaluate() {
    return this.store.db.transaction(async (tx) => {
      const [job] = await tx
        .select({ rule: alertRules, run: runs })
        .from(alertJobs)
        .innerJoin(alertRules, eq(alertRules.id, alertJobs.ruleId))
        .innerJoin(runs, and(eq(runs.id, alertJobs.runId), eq(runs.projectId, alertRules.projectId)))
        .where(eq(alertJobs.processed, false))
        .orderBy(asc(alertJobs.createdAt), asc(alertJobs.ruleId), asc(alertJobs.runId))
        .limit(1)
        .for('update', { of: alertJobs, skipLocked: true });
      if (!job) return false;
      const { rule, run } = job;
      await tx
        .update(alertJobs)
        .set({ processed: true })
        .where(and(eq(alertJobs.ruleId, rule.id), eq(alertJobs.runId, run.id)));
      if (!rule.enabled || !run.completedAt) return true;
      const record: typeof researchAlerts.$inferInsert = {
        projectId: run.projectId,
        ruleId: rule.id,
        runId: run.id,
        trigger: rule.trigger,
        sinkId: rule.sinkId,
        observedAt: run.completedAt,
        delivery: rule.sinkId === inboxId ? 'delivered' : 'queued',
        deliveredAt: rule.sinkId === inboxId ? new Date() : null,
      };
      if (rule.trigger === 'rank-changed') {
        const current = position(run.observations);
        if (!current || run.status !== 'completed') return true;
        const [previous] = await tx
          .select({ id: runs.id, observations: runs.observations })
          .from(runs)
          .where(
            and(
              eq(runs.projectId, run.projectId),
              eq(runs.series, run.series),
              eq(runs.status, 'completed'),
              lt(runs.completedAt, run.completedAt),
            ),
          )
          .orderBy(desc(runs.completedAt), desc(runs.id))
          .limit(1);
        const baseline = previous && position(previous.observations);
        if (
          !baseline ||
          current.context !== baseline.context ||
          current.value === baseline.value ||
          current.date <= baseline.date ||
          (current.supplierSearchId && current.supplierSearchId === baseline.supplierSearchId)
        )
          return true;
        Object.assign(record, {
          baselineRunId: previous.id,
          previousPosition: baseline.value,
          currentPosition: current.value,
          observedAt: current.date,
        });
      } else if (rule.trigger === 'listing-removed') {
        if (run.capability !== listingCheck) return true;
      } else if (rule.trigger === 'outreach-needs-you') {
        if (run.capability !== outreachReply) return true;
      } else if (rule.trigger === 'pitch-drafted') {
        if (run.capability !== pitchDraft) return true;
      } else if (rule.trigger === 'mention-live' || rule.trigger === 'mention-removed') {
        if (run.capability !== placementCheck) return true;
      } else if (rule.trigger === weeklyTrigger) {
        if (run.capability !== submissionDigest) return true;
      } else if (run.status !== 'failed') return true;
      await tx.insert(researchAlerts).values(record).onConflictDoNothing();
      return true;
    });
  }

  private async deliver() {
    const db = this.store.db;
    const claim = await db.transaction(async (tx) => {
      const [row] = await tx
        .select({ alert: researchAlerts, tenant: projects.tenant, enabled: alertRules.enabled })
        .from(researchAlerts)
        .innerJoin(projects, eq(projects.id, researchAlerts.projectId))
        .innerJoin(alertRules, eq(alertRules.id, researchAlerts.ruleId))
        .where(
          and(
            inArray(researchAlerts.delivery, ['queued', 'delivering']),
            lte(researchAlerts.availableAt, sql`now()`),
          ),
        )
        .orderBy(asc(researchAlerts.availableAt), asc(researchAlerts.id))
        .limit(1)
        .for('update', { of: researchAlerts, skipLocked: true });
      if (!row) return;
      const sink = this.sinks.get(row.tenant, row.alert.sinkId);
      const byId = eq(researchAlerts.id, row.alert.id);
      if (!row.enabled || !sink || row.alert.attempts >= 3) {
        await tx
          .update(researchAlerts)
          .set({ delivery: !row.enabled || !sink ? 'suppressed' : 'failed', lease: null })
          .where(byId);
        return { skipped: true } as const;
      }
      const lease = randomUUID();
      const attempts = row.alert.attempts + 1;
      await tx
        .update(researchAlerts)
        .set({ lease, attempts, delivery: 'delivering', availableAt: sql`now() + interval '1 minute'` })
        .where(byId);
      return { skipped: false, alert: row.alert, sink, lease, attempts } as const;
    });
    if (!claim) return false;
    if (claim.skipped) return true;
    const { alert, lease, sink, attempts } = claim;
    const where = and(eq(researchAlerts.id, alert.id), eq(researchAlerts.lease, lease));
    const event: ResearchAlertEvent = {
      version: 1,
      id: alert.id,
      projectId: alert.projectId,
      trigger: alert.trigger,
      runId: alert.runId,
      baselineRunId: alert.baselineRunId,
      observedAt: alert.observedAt.toISOString(),
      previousPosition: alert.previousPosition,
      currentPosition: alert.currentPosition,
    };
    try {
      await deliverWithinDeadline(sink, event);
    } catch {
      await db
        .update(researchAlerts)
        .set({
          lease: null,
          delivery: attempts >= 3 ? 'failed' : 'queued',
          availableAt: new Date(Date.now() + 5000 * attempts),
        })
        .where(where);
      return true;
    }
    await db
      .update(researchAlerts)
      .set({ delivery: 'delivered', deliveredAt: new Date(), lease: null })
      .where(where);
    return true;
  }
}
