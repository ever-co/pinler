import { Inject, Injectable } from '@nestjs/common';
import { and, asc, desc, eq, lte } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import { DestinationsService } from './destinations.service.js';
import { pinlerSeries } from './pinler-series.js';
import { alertJobs, alertRules, projects, runs, submissionEvents, submissions, type SubmissionState } from './schema.js';

const week = 7 * 86_400_000;

export const submissionDigest = 'submission-digest';
export const weeklyTrigger = 'submissions-weekly';

// Only what a destination did, or what Pinler sent, is news. Drafts, approvals and a person's own withdrawals are not.
const reported: SubmissionState[] = ['sent', 'needs_you', 'accepted', 'listed', 'declined', 'removed'];

export interface DigestEvent {
  submissionId: string;
  state: SubmissionState;
  createdAt: Date;
}

export interface WeekChange {
  submissionId: string;
  from: SubmissionState | null;
  to: SubmissionState;
}

// Each entry whose last state in the window differs from its state before the window. Events come oldest first.
export function weekChanges(events: DigestEvent[], since: Date): WeekChange[] {
  const before = new Map<string, SubmissionState>();
  const after = new Map<string, SubmissionState>();
  for (const event of events) {
    const inWindow = event.createdAt > since;
    if (inWindow) after.set(event.submissionId, event.state);
    if (!inWindow) before.set(event.submissionId, event.state);
  }
  const changes: WeekChange[] = [];
  for (const [submissionId, to] of after) {
    const from = before.get(submissionId) ?? null;
    if (from === to) continue;
    if (!reported.includes(to)) continue;
    changes.push({ submissionId, from, to });
  }
  return changes;
}

// Once a week, for each project with an enabled weekly summary rule, the week's changes are kept as a completed
// submission digest run, the record its alerts name. A week without changes is recorded too, and sends nothing.
@Injectable()
export class SubmissionDigest {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(DestinationsService) private readonly destinations: DestinationsService) {}

  async sendDue(now = new Date()) {
    const due = await this.storage.db.selectDistinct({ projectId: alertRules.projectId }).from(alertRules)
      .where(and(eq(alertRules.trigger, weeklyTrigger), eq(alertRules.enabled, true)));
    for (const { projectId } of due) await this.digest(projectId, now);
  }

  private name(destinationId: string) {
    try {
      return this.destinations.playbook(destinationId).name;
    } catch {
      return destinationId;
    }
  }

  // The project row is locked first, so two instances cannot record the same week twice.
  private digest(projectId: string, now: Date) {
    return this.storage.db.transaction(async tx => {
      await tx.select({ id: projects.id }).from(projects).where(eq(projects.id, projectId)).for('update');
      const [last] = await tx.select({ completedAt: runs.completedAt }).from(runs)
        .where(and(eq(runs.projectId, projectId), eq(runs.capability, submissionDigest)))
        .orderBy(desc(runs.completedAt)).limit(1);
      const lastAt = last?.completedAt ?? null;
      const recent = lastAt !== null && now.getTime() - lastAt.getTime() < week;
      if (recent) return;
      const since = lastAt ?? new Date(now.getTime() - week);
      const events = await tx.select({ submissionId: submissionEvents.submissionId, state: submissionEvents.state,
        createdAt: submissionEvents.createdAt, destinationId: submissions.destinationId, receipt: submissions.receipt })
        .from(submissionEvents).innerJoin(submissions, eq(submissions.id, submissionEvents.submissionId))
        .where(and(eq(submissions.projectId, projectId), lte(submissionEvents.createdAt, now)))
        .orderBy(asc(submissionEvents.createdAt), asc(submissionEvents.id));
      const entries = new Map(events.map(event => [event.submissionId, event]));
      const observations = weekChanges(events, since).map(change => {
        const entry = entries.get(change.submissionId)!;
        return { kind: 'submission', label: this.name(entry.destinationId), value: change.to, url: entry.receipt?.url,
          details: { submissionId: change.submissionId, destinationId: entry.destinationId, from: change.from } };
      });
      const [run] = await tx.insert(runs).values({ projectId, providerId: 'pinler', capability: submissionDigest,
        input: { since: since.toISOString(), until: now.toISOString() }, series: pinlerSeries('digest:' + projectId), status: 'completed',
        observations, startedAt: now, completedAt: now }).returning({ id: runs.id });
      if (!observations.length) return;
      const rules = await tx.select({ id: alertRules.id }).from(alertRules).where(and(eq(alertRules.projectId, projectId),
        eq(alertRules.trigger, weeklyTrigger), eq(alertRules.enabled, true)));
      if (!rules.length) return;
      await tx.insert(alertJobs).values(rules.map(rule => ({ ruleId: rule.id, runId: run!.id }))).onConflictDoNothing();
    });
  }
}
