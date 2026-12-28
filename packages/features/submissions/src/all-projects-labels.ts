// SPDX-License-Identifier: Apache-2.0
// The words of the report of all projects, and of copying a campaign from one project to others.
import type { CampaignBrief, CampaignCopies, ProjectSubmissions, SubmissionCounts } from '@ever-pinler/runtime-api-client/api';
import { text } from './texts/texts.ts';

/** The most projects one copy of a campaign reaches. */
export const mostCopies = 20;

/** The other projects of the workspace, those a campaign can be copied to. */
export function othersOf(lines: readonly ProjectSubmissions[], project: string) {
  return lines.filter((line) => line.projectId !== project);
}

/** A project's entries by stage, in one line. */
export function entryStages(entries: SubmissionCounts) {
  return text('entryStages', { prepared: entries.prepared, needsYou: entries.needsYou, sent: entries.sent, listed: entries.listed });
}

/** A project's campaign in one line: how far its targets got and its pace, or that it has none. */
export function campaignBrief(campaign: CampaignBrief | null) {
  if (!campaign) return text('noCampaign');
  const entries = text('entries', { count: campaign.paceCount });
  const pace = text('campaignPace', { entries, per: text(`pace.${campaign.pacePer}`) });
  const approved = text('targetsApproved', { approved: campaign.approved, size: campaign.size });
  if (campaign.paused) return text('campaignBriefPaused', { approved, pace });
  return text('campaignBrief', { approved, pace });
}

/** What a copy did, named by the projects it reached. */
export function copiedNote(copied: CampaignCopies, lines: readonly ProjectSubmissions[]) {
  const names = copied.copies.map((copy) => lines.find((line) => line.projectId === copy.projectId)?.name ?? copy.projectId);
  const proposed = copied.copies.reduce((total, copy) => total + copy.proposed, 0);
  const reached = text('campaignCopied', { count: copied.copies.length, names: names.join(', ') });
  return `${reached} ${text('destinationsProposed', { count: proposed })}`;
}

/** The copy button names how many projects are picked. */
export function copyButton(picked: number) {
  if (picked === 0) return text('copyCampaignNone');
  return text('copyCampaignButton', { count: picked });
}
