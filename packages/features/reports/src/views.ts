// SPDX-License-Identifier: Apache-2.0
import type { ReportSettings } from '@ever-pinler/contract-feature';
import type { SavedView, SavedViewReport } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

/** Where the views of a project are kept while the app is open. */
export const viewsKey = (project: string) => ['reports', 'views', project] as const;

/** Where one view is kept while the app is open. */
export const viewKey = (project: string, view: string) => ['reports', 'view', project, view] as const;

const pages: Record<SavedViewReport, string> = {
  'answer-cohorts': 'answer-cohorts',
  'audit-history': 'audit-history/history',
};

/** What stands between two parts of a line. */
export const separator = ' · ';

/** The page of a report. */
export const pageOf = (base: string, report: SavedViewReport) => `${base}/${pages[report]}`;

/** The address that opens the report of a view with its filters. */
export function addressOf(base: string, view: Pick<SavedView, 'id' | 'report'>): string {
  return `${pageOf(base, view.report)}?view=${encodeURIComponent(view.id)}`;
}

const selected = { baselineId: 'baseline', currentId: 'current' } as const;

/** The filters of a view that name an audit which is gone since. */
export function goneFrom({ filters, selections }: Pick<SavedView, 'filters' | 'selections'>) {
  if ('baselineFrom' in filters || !selections) return [];
  return (['baselineId', 'currentId'] as const).filter((filter) => filters[filter] && !selections[selected[filter]]);
}

/** What a report shows for a view: its filters, without an audit that is gone. */
export function settingsOf(view: Pick<SavedView, 'filters' | 'selections'>): ReportSettings {
  const gone: readonly string[] = goneFrom(view);
  return Object.fromEntries(Object.entries(view.filters).filter(([filter]) => !gone.includes(filter)));
}

/** A day of a report, which counts in UTC, in the words of the reader's language. */
const dayOf = (day: string) => inBrowserLanguage.moment(day, { dateStyle: 'medium', timeZone: 'UTC' });

function daysOf({ from, to }: { from?: string; to?: string }): string {
  if (from && to) return text('range', { from: dayOf(from), to: dayOf(to) });
  if (from) return text('fromDate', { from: dayOf(from) });
  return to ? text('toDate', { to: dayOf(to) }) : text('allDates');
}

/** What a view asks for, in parts that a narrow page puts below each other. */
export function summaryOf({ filters }: Pick<SavedView, 'filters'>): string[] {
  if ('baselineFrom' in filters) {
    const { baselineFrom, baselineTo, currentFrom, currentTo } = filters;
    const windows = {
      baselineFrom: dayOf(baselineFrom),
      baselineTo: dayOf(baselineTo),
      currentFrom: dayOf(currentFrom),
      currentTo: dayOf(currentTo),
    };
    return text('windows', windows).split(separator);
  }
  const parts = [daysOf(filters)];
  if (filters.baselineId) parts.push(text('baselineSelected'));
  if (filters.currentId) parts.push(text('currentSelected'));
  return parts;
}
