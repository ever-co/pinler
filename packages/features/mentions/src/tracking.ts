// SPDX-License-Identifier: Apache-2.0
// Asking the saved questions on a schedule: which routes can, what each asks for, and what a preview says.
import type {
  BuyerQuestionEstimate,
  BuyerQuestionRoute,
  BuyerQuestionTracking,
  ConnectionsInputField,
  ConnectionsProvider,
} from '@ever-pinler/runtime-api-client/api';
import { text } from './texts/texts.ts';

const minutesInDay = 1440;

export const trackingIntervals = [1440, 10_080, 20_160, 43_200] as const;
export type TrackingInterval = (typeof trackingIntervals)[number];
export const usualInterval: TrackingInterval = 20_160;

export const intervalName = (minutes: TrackingInterval) => text(`interval.${minutes}`);
const knownInterval = (minutes: number) => trackingIntervals.find((one) => one === minutes);
export const intervalOf = (value: string) => knownInterval(Number(value)) ?? usualInterval;

/** An interval inside a sentence, such as "every 2 weeks". */
export function intervalWords(minutes: number): string {
  const known = knownInterval(minutes);
  if (known) return intervalName(known).toLowerCase();
  const days = minutes / minutesInDay;
  if (Number.isInteger(days)) return text('everyDays', { days });
  return text('everyMinutes', { minutes });
}

/** The fields the questions fill on every route, so nobody is asked for them. */
const filledByQuestions = ['prompt', 'brand', 'comparisonDomains'];

function isLiveAnswerRoute(provider: ConnectionsProvider): boolean {
  const answers = provider.capabilities.includes('answers');
  const isImport = (provider.operations.answers?.sampleFields?.length ?? 0) > 0;
  return provider.enabled && provider.configured && answers && !isImport;
}

/** Routes that can ask an answer engine on a schedule. An import only records an answer somebody already has. */
export const liveAnswerRoutes = (providers: readonly ConnectionsProvider[]) => providers.filter(isLiveAnswerRoute);

/** The route's own fields, such as its engine or model. */
export function routeFields(provider: ConnectionsProvider): ConnectionsInputField[] {
  const fields = provider.operations.answers?.fields ?? [];
  return fields.filter((field) => !filledByQuestions.includes(field.name));
}

export type RouteValues = Readonly<Record<string, string>>;

/** The filled fields as the server takes them: an empty one is left out, and a number is sent as one. */
export function optionsOf(fields: readonly ConnectionsInputField[], values: RouteValues): Record<string, unknown> {
  const options: Record<string, unknown> = {};
  for (const field of fields) {
    const value = (values[field.name] ?? '').trim();
    if (value) options[field.name] = field.type === 'number' ? Number(value) : value;
  }
  return options;
}

function timingOf(route: BuyerQuestionRoute): string {
  if (route.enabled === false) return text('routePaused');
  if (route.intervalMinutes === null) return text('savedNotScheduled');
  return intervalWords(route.intervalMinutes);
}

/** A route that asks a question, with its options and how often. */
export function routeLine(route: BuyerQuestionRoute, providerName: string): string {
  const options = [route.engine, route.model].map((option) => option?.trim()).filter(Boolean);
  return `${[providerName, ...options].join(' · ')}, ${timingOf(route)}`;
}

/** A schedule that runs less than once in 30 days still counts as one run, so a preview never says 0. */
function wholeRuns(runs: number): number {
  if (runs <= 0) return 0;
  return Math.max(1, Math.round(runs));
}

type Preview = Pick<BuyerQuestionTracking, 'toTrack' | 'toUpdate' | 'alreadyTracked' | 'runsPer30Days'>;

export function previewLine(preview: Preview): string {
  const { toTrack, toUpdate, alreadyTracked, runsPer30Days } = preview;
  const updates = toUpdate > 0 ? text('takesNames', { count: toUpdate }) : '';
  if (toTrack === 0) return updates ? text('nothingNewBut', { updates }) : text('nothingNew');
  const schedules = text('newSchedules', { count: toTrack });
  const runs = text('runs', { count: wholeRuns(runsPer30Days) });
  const known = alreadyTracked > 0 ? text('alreadyAsked', { count: alreadyTracked }) : '';
  return [text('previewLine', { schedules, runs }), known, updates].filter(Boolean).join(' ');
}

export function confirmLabel(preview: Pick<Preview, 'toTrack' | 'toUpdate'>): string {
  if (preview.toTrack > 0) return text('confirmSchedule', { count: preview.toTrack });
  return text('confirmUpdate', { count: preview.toUpdate });
}

type Done = Pick<BuyerQuestionTracking, 'tracked' | 'updated'>;

/** Whether an answer reports what was done, and not what would be. */
export const isApplied = (result: Done) => result.tracked.length + result.updated.length > 0;

/** Whether a preview has anything left to confirm. */
export const canConfirm = (result: Done & Preview) => !isApplied(result) && result.toTrack + result.toUpdate > 0;

export function trackedLine({ tracked, updated }: Done): string {
  const parts = [
    tracked.length > 0 ? text('scheduled', { count: tracked.length }) : '',
    updated.length > 0 ? text('updated', { count: updated.length }) : '',
    text('whereTheyShow'),
  ];
  return parts.filter(Boolean).join(' ');
}

/** What one run reserves and what comparable runs cost before. */
export function costLine({ plannedCalls, meteredRuns, cost }: BuyerQuestionEstimate): string {
  const reserved = plannedCalls === null ? text('meteredRuns', { count: meteredRuns }) : text('plannedCalls', { count: plannedCalls });
  if (!cost) return `${reserved} ${text('noPastCost')}`;
  const { minimum, maximum, currency, samples } = cost;
  return `${reserved} ${text('pastCost', { minimum, maximum, currency, samples })}`;
}
