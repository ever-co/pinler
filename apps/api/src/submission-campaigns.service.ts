import { Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, countDistinct, desc, eq, gte, max } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import { DestinationsService, summary as destinationSummary } from './destinations.service.js';
import type { CampaignTargetDto, SubmissionCampaignDto } from './dto.js';
import { ProductProfilesService } from './product-profiles.service.js';
import { submissionCampaigns, submissionCampaignTargets, submissionEvents, submissions, type CampaignPace,
  type CampaignTargetState, type SubmissionState } from './schema.js';

type CampaignRow = typeof submissionCampaigns.$inferSelect;
type TargetRow = typeof submissionCampaignTargets.$inferSelect;
type Progress = { id: string; state: SubmissionState };
type Recommendation = Awaited<ReturnType<DestinationsService['recommend']>>[number];
export type DueStep = 'prepare' | 'approve' | 'send';

export const defaultCampaignSize = 25;
const paceDays: Record<CampaignPace, number> = { day: 1, week: 7 };
const decisions: Record<CampaignTargetDto['decision'], CampaignTargetState> = { approve: 'approved', drop: 'dropped' };
const wholeRanking = { limit: Number.MAX_SAFE_INTEGER, offset: 0 };

// An approved target stays due until its entry goes out. A target whose entry is on its way or closed is left to the
// submission itself.
export function dueStep(progress: Progress | null): DueStep | null {
  if (!progress) return 'prepare';
  if (progress.state === 'draft') return 'approve';
  if (progress.state === 'approved') return 'send';
  return null;
}

function proposable(item: Recommendation) {
  const takesEntries = item.destination.method !== 'none';
  const free = item.submission === null;
  const eligible = item.eligibility.eligible;
  return takesEntries && free && eligible;
}

@Injectable()
export class SubmissionCampaignsService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(DestinationsService) private readonly destinations: DestinationsService) {}
  private get db() { return this.storage.db; }

  async read(tenant: string, projectId: string) {
    await this.profiles.find(tenant, projectId);
    const [campaign] = await this.db.select().from(submissionCampaigns).where(eq(submissionCampaigns.projectId, projectId));
    if (!campaign) return { campaign: null, targets: [], pace: null, due: [] };
    return this.view(campaign);
  }

  // Saving refreshes the proposed targets from the goal's ranking. Approved and dropped targets stay as the person left
  // them, and follow the new ranking's order.
  async save(tenant: string, projectId: string, input: SubmissionCampaignDto) {
    const goal = input.goal ?? 'fit';
    const size = input.size ?? defaultCampaignSize;
    const ranked = await this.destinations.recommend(tenant, projectId, wholeRanking, goal);
    const ordered = ranked.map((item, index) => ({ item, position: index + 1 }));
    const positions = new Map(ordered.map(entry => [entry.item.destination.id, entry.position]));
    const values = { goal, size, paceCount: input.paceCount, pacePer: input.pacePer, paused: input.paused ?? false };
    const campaign = await this.db.transaction(async tx => {
      const [saved] = await tx.insert(submissionCampaigns).values({ projectId, ...values })
        .onConflictDoUpdate({ target: submissionCampaigns.projectId, set: { ...values, updatedAt: new Date() } }).returning();
      await tx.delete(submissionCampaignTargets).where(and(eq(submissionCampaignTargets.projectId, projectId),
        eq(submissionCampaignTargets.state, 'proposed')));
      const decided = await tx.select().from(submissionCampaignTargets).where(eq(submissionCampaignTargets.projectId, projectId));
      for (const target of decided) {
        const position = positions.get(target.destinationId);
        if (position === undefined) continue;
        await tx.update(submissionCampaignTargets).set({ position }).where(and(eq(submissionCampaignTargets.projectId, projectId),
          eq(submissionCampaignTargets.destinationId, target.destinationId)));
      }
      const taken = new Set(decided.map(target => target.destinationId));
      const approved = decided.filter(target => target.state === 'approved').length;
      const room = Math.max(0, size - approved);
      const open = ordered.filter(entry => proposable(entry.item)).filter(entry => !taken.has(entry.item.destination.id));
      const proposals = open.slice(0, room).map(entry => ({ projectId, destinationId: entry.item.destination.id,
        state: 'proposed' as const, position: entry.position }));
      if (proposals.length) await tx.insert(submissionCampaignTargets).values(proposals);
      return saved!;
    });
    return this.view(campaign);
  }

  // A destination outside the proposed list can be approved or dropped too: it joins the list after the others.
  async decide(tenant: string, projectId: string, input: CampaignTargetDto) {
    const campaign = await this.campaign(tenant, projectId);
    const playbook = this.destinations.playbook(input.destinationId);
    const state = decisions[input.decision];
    const [last] = await this.db.select({ position: max(submissionCampaignTargets.position) }).from(submissionCampaignTargets)
      .where(eq(submissionCampaignTargets.projectId, projectId));
    const position = (last?.position ?? 0) + 1;
    const decidedAt = new Date();
    await this.db.insert(submissionCampaignTargets).values({ projectId, destinationId: playbook.id, state, position, decidedAt })
      .onConflictDoUpdate({ target: [submissionCampaignTargets.projectId, submissionCampaignTargets.destinationId],
        set: { state, decidedAt } });
    return this.view(campaign);
  }

  async approveAll(tenant: string, projectId: string) {
    const campaign = await this.campaign(tenant, projectId);
    await this.db.update(submissionCampaignTargets).set({ state: 'approved', decidedAt: new Date() })
      .where(and(eq(submissionCampaignTargets.projectId, projectId), eq(submissionCampaignTargets.state, 'proposed')));
    return this.view(campaign);
  }

  private async campaign(tenant: string, projectId: string) {
    await this.profiles.find(tenant, projectId);
    const [campaign] = await this.db.select().from(submissionCampaigns).where(eq(submissionCampaigns.projectId, projectId));
    if (!campaign) throw new NotFoundException('This product has no campaign yet. Save one first.');
    return campaign;
  }

  private describe(destinationId: string) {
    try {
      return destinationSummary(this.destinations.playbook(destinationId));
    } catch {
      return null;
    }
  }

  // The newest submission of each destination tells where its target stands.
  private async progress(projectId: string) {
    const rows = await this.db.selectDistinctOn([submissions.destinationId], { destinationId: submissions.destinationId,
      id: submissions.id, state: submissions.state }).from(submissions).where(eq(submissions.projectId, projectId))
      .orderBy(submissions.destinationId, desc(submissions.createdAt), desc(submissions.id));
    return new Map<string, Progress>(rows.map(row => [row.destinationId, { id: row.id, state: row.state }]));
  }

  // Every entry sent for the product counts toward the pace, whether it went through the campaign or not.
  private async sentSince(projectId: string, since: Date) {
    const [row] = await this.db.select({ total: countDistinct(submissionEvents.submissionId) }).from(submissionEvents)
      .innerJoin(submissions, eq(submissions.id, submissionEvents.submissionId))
      .where(and(eq(submissions.projectId, projectId), eq(submissionEvents.kind, 'sent'), gte(submissionEvents.createdAt, since)));
    return Number(row?.total ?? 0);
  }

  private target(row: TargetRow, progress: Progress | null) {
    const destination = this.describe(row.destinationId);
    let next: DueStep | null = null;
    const approved = row.state === 'approved';
    if (approved && destination) next = dueStep(progress);
    return { destinationId: row.destinationId, destination, state: row.state, position: row.position, decidedAt: row.decidedAt,
      submission: progress, next };
  }

  private async view(campaign: CampaignRow) {
    const rows = await this.db.select().from(submissionCampaignTargets)
      .where(eq(submissionCampaignTargets.projectId, campaign.projectId))
      .orderBy(asc(submissionCampaignTargets.position), asc(submissionCampaignTargets.destinationId));
    const progress = await this.progress(campaign.projectId);
    const targets = rows.map(row => this.target(row, progress.get(row.destinationId) ?? null));
    const since = new Date(Date.now() - paceDays[campaign.pacePer] * 86400000);
    const sent = await this.sentSince(campaign.projectId, since);
    const remaining = Math.max(0, campaign.paceCount - sent);
    let due = targets.filter(target => target.next !== null).slice(0, remaining);
    if (campaign.paused) due = [];
    const { projectId: _, ...settings } = campaign;
    return { campaign: settings, targets, pace: { count: campaign.paceCount, per: campaign.pacePer, sent, remaining }, due };
  }
}
