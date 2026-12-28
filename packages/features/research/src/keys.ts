// SPDX-License-Identifier: Apache-2.0
/** The id of a brief on its page, which a link names after `#`. */
export const briefId = (id: string) => `brief-${id}`;

/** The id of a saved check on the watchlist. */
export const watchId = (id: string) => `watch-${id}`;

/** Where the action plan of a project is kept while the app is open. */
export const actionsKey = (project: string) => ['research', 'actions', project] as const;

/** Where the figures of a project over some days are kept while the app is open. */
export const dashboardKey = (project: string, days: number) => ['research', 'dashboard', project, days] as const;

/** Where the briefs of a project are kept while the app is open. */
export const briefsKey = (project: string) => ['research', 'briefs', project] as const;

/** Where the month of the workspace is kept while the app is open. */
export const usageKey = ['research', 'usage'] as const;

/** Where the research packs a project can use are kept while the app is open. */
export const packsKey = (project: string) => ['research', 'packs', project] as const;

/** Where one pack is kept as the project would save it. */
export const packKey = (project: string, pack: string) => ['research', 'packs', project, pack] as const;
