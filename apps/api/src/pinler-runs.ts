import { and, eq } from 'drizzle-orm';
import type { ResearchAlertTrigger } from '@ever-pinler/plugin-sdk';
import type { ResearchDatabase } from './database.js';
import { pinlerSeries } from './pinler-series.js';
import { alertJobs, alertRules, runs, type Observation } from './schema.js';

export type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];

export interface PinlerEvent {
  projectId: string;
  capability: string;
  seriesKey: string;
  input: Record<string, unknown>;
  observation: Observation;
  trigger: ResearchAlertTrigger;
  observedAt: Date;
}

// Something Pinler observes on its own is kept as a completed run, the record an alert names, and queues the
// project's enabled rules for its trigger.
export async function recordPinlerEvent(tx: Transaction, event: PinlerEvent) {
  const [run] = await tx.insert(runs).values({ projectId: event.projectId, providerId: 'pinler', capability: event.capability,
    input: event.input, series: pinlerSeries(event.seriesKey), status: 'completed', observations: [event.observation],
    startedAt: event.observedAt, completedAt: event.observedAt }).returning({ id: runs.id });
  const rules = await tx.select({ id: alertRules.id }).from(alertRules).where(and(eq(alertRules.projectId, event.projectId),
    eq(alertRules.trigger, event.trigger), eq(alertRules.enabled, true)));
  if (!rules.length) return;
  await tx.insert(alertJobs).values(rules.map(rule => ({ ruleId: rule.id, runId: run!.id }))).onConflictDoNothing();
}
