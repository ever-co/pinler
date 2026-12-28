// SPDX-License-Identifier: Apache-2.0
// What the pages of agency reports share without drawing anything.
import type { Coverage } from '@ever-pinler/runtime-api-client/api';

/** The kinds an answer can fall into, in the order the old pages gave them. */
export const buckets = [
  'competing-no-owned',
  'owned-cited',
  'other-sources',
  'empty-list',
  'partial-list',
  'missing-list',
  'unattributed',
  'no-answer',
] as const satisfies readonly (keyof Coverage)[];

/** The sources of one page of a report. */
export const sourcesAtOnce = 5;

/** A report has at most this many sources, so one read holds them all. */
export const mostSources = 20;

/** The form of the token of a shared agency report. */
export const agencyLinkShape = /^pshr_[A-Za-z0-9_-]{43}$/;

/** The link to hand over. The token stands after `#`, so no server on the way sees it. */
export const agencyLink = (origin: string, report: string, token: string) =>
  `${origin}/shared/agency/${encodeURIComponent(report)}#${token}`;

/** Where the last page of a list begins, for a list that became shorter while somebody read its end. */
export const lastPage = (total: number, size: number) => Math.max(0, (Math.ceil(total / size) - 1) * size);

/** How long a link to a report can work, in hours: a day, a week, a month. */
export const linkLifetimes = [24, 168, 720] as const;
export const usualLifetime = 168;

export const reportsKey = (project: string) => ['agency-reports', project] as const;
