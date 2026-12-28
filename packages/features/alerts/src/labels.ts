// SPDX-License-Identifier: Apache-2.0
import type { IconName } from '@ever-pinler/kit-ui';
import type { AlertTrigger, ResearchAlert } from '@ever-pinler/runtime-api-client/api';
import { text } from './texts/texts.ts';

/** The kinds of alert of this build, in the order of the API document. A new kind on the server fails the type check here. */
export const kinds = [
  'outreach-needs-you',
  'pitch-drafted',
  'mention-live',
  'mention-removed',
  'run-failed',
  'rank-changed',
  'visibility-late',
  'visibility-ceiling',
  'visibility-answers-leaving',
  'visibility-drop',
  'visibility-content-gap',
  'visibility-asked',
  'visibility-weekly',
  'visibility-new-competitor',
  'clicks-fell',
  'page-left-index',
  'listing-removed',
  'submissions-weekly',
  'destinations-found',
  'link-back-missing',
] as const satisfies readonly AlertTrigger[];

type Covered = (typeof kinds)[number];
/** Every kind the server names has its texts here. */
const everyKind: Record<AlertTrigger, Covered> = {
  'outreach-needs-you': 'outreach-needs-you',
  'pitch-drafted': 'pitch-drafted',
  'mention-live': 'mention-live',
  'mention-removed': 'mention-removed',
  'run-failed': 'run-failed',
  'rank-changed': 'rank-changed',
  'visibility-late': 'visibility-late',
  'visibility-ceiling': 'visibility-ceiling',
  'visibility-answers-leaving': 'visibility-answers-leaving',
  'visibility-drop': 'visibility-drop',
  'visibility-content-gap': 'visibility-content-gap',
  'visibility-asked': 'visibility-asked',
  'visibility-weekly': 'visibility-weekly',
  'visibility-new-competitor': 'visibility-new-competitor',
  'clicks-fell': 'clicks-fell',
  'page-left-index': 'page-left-index',
  'listing-removed': 'listing-removed',
  'submissions-weekly': 'submissions-weekly',
  'destinations-found': 'destinations-found',
  'link-back-missing': 'link-back-missing',
};

const known = (kind: AlertTrigger): Covered => everyKind[kind];

export const kindLabel = (kind: AlertTrigger) => text(`kind.${known(kind)}`);
export const kindNote = (kind: AlertTrigger) => text(`note.${known(kind)}`);

/** What an alert says of itself: its kind, and for one of a run what the run was and which places it found. */
type AlertFacts = Pick<ResearchAlert, 'trigger'> &
  Partial<Pick<ResearchAlert, 'previousPosition' | 'currentPosition' | 'providerId' | 'capability' | 'scheduleId' | 'runId' | 'baselineRunId'>>;

export function headlineOf(alert: AlertFacts) {
  const kind = known(alert.trigger);
  if (kind !== 'rank-changed') return text(`headline.${kind}`);
  return text('headline.rank-changed', { previous: alert.previousPosition ?? '', current: alert.currentPosition ?? '' });
}

/** Where an alert comes from. One of a run names the supplier, what was asked and who started it; the rest is Pinler's own work. */
export function sourceOf(alert: AlertFacts) {
  const kind = known(alert.trigger);
  if (kind !== 'run-failed' && kind !== 'rank-changed') return text(`source.${kind}`);
  const start = alert.scheduleId ? text('scheduled') : text('manual');
  return text('source.run', { provider: alert.providerId ?? '', capability: alert.capability ?? '', start });
}

/** The icon of the module that raised an alert, as the sidebar shows that module. */
const iconByKind: Record<Covered, IconName> = {
  'outreach-needs-you': 'message-square-quote',
  'pitch-drafted': 'message-square-quote',
  'mention-live': 'message-square-quote',
  'mention-removed': 'message-square-quote',
  'run-failed': 'search',
  'rank-changed': 'search',
  'visibility-late': 'message-square',
  'visibility-ceiling': 'message-square',
  'visibility-answers-leaving': 'message-square',
  'visibility-drop': 'message-square',
  'visibility-content-gap': 'message-square',
  'visibility-asked': 'message-square',
  'visibility-weekly': 'message-square',
  'visibility-new-competitor': 'message-square',
  'clicks-fell': 'chart-line',
  'page-left-index': 'chart-line',
  'listing-removed': 'send',
  'submissions-weekly': 'send',
  'destinations-found': 'send',
  'link-back-missing': 'send',
};
export const iconOf = (alert: Pick<ResearchAlert, 'trigger'>) => iconByKind[known(alert.trigger)];

export interface Lead {
  label: string;
  href: string;
}

/** Where an alert leads in the project: its run, the page of the module that raised it, and the run it was compared with. */
export function leadsOf(alert: AlertFacts, base: string): Lead[] {
  const runs = (id: string | null | undefined, label: string): Lead[] => (id ? [{ label, href: `${base}/runs/${id}` }] : []);
  return [...runs(alert.runId, text('run')), ...pageOf(known(alert.trigger), base), ...runs(alert.baselineRunId, text('previousRun'))];
}

function pageOf(kind: Covered, base: string): Lead[] {
  if (kind === 'run-failed' || kind === 'rank-changed') return [];
  const byMentions: readonly Covered[] = ['outreach-needs-you', 'pitch-drafted', 'mention-live', 'mention-removed'];
  if (byMentions.includes(kind)) return [{ label: text('mentions'), href: `${base}/mentions` }];
  const bySubmissions: readonly Covered[] = ['listing-removed', 'submissions-weekly', 'destinations-found', 'link-back-missing'];
  if (bySubmissions.includes(kind)) return [{ label: text('submissions'), href: `${base}/submissions` }];
  if (kind === 'visibility-late') return [{ label: text('engines'), href: `${base}/visibility/engines` }];
  if (kind === 'visibility-ceiling') return [{ label: text('cost'), href: `${base}/visibility/cost` }];
  if (kind === 'visibility-answers-leaving') return [{ label: text('visibilitySettings'), href: `${base}/visibility/settings` }];
  if (kind === 'visibility-asked') return [{ label: text('visibilityComments'), href: `${base}/visibility` }];
  if (kind === 'visibility-new-competitor') return [{ label: text('brand'), href: `${base}/visibility/brand` }];
  if (kind === 'visibility-weekly') return [{ label: text('visibility'), href: `${base}/visibility` }];
  // It compares two weeks; the usual month of the page would not show the fall.
  if (kind === 'visibility-drop') return [{ label: text('visibility'), href: `${base}/visibility?days=7` }];
  if (kind === 'visibility-content-gap') return [{ label: text('sources'), href: `${base}/visibility/sources` }];
  if (kind === 'clicks-fell') return [{ label: text('searchPerformance'), href: `${base}/site-data` }];
  return [{ label: text('indexing'), href: `${base}/site-data/indexing` }];
}

/** Where the delivery of an alert stands, in words. */
export const deliveryLabel = (delivery: ResearchAlert['delivery']) => (delivery === 'partly-delivered' ? text('partlyDelivered') : delivery);

/** An alert whose delivery outside of Pinler failed or was held back may be sent again. */
export const mayRetry = (alert: Pick<ResearchAlert, 'delivery'>) => alert.delivery === 'failed' || alert.delivery === 'suppressed';
