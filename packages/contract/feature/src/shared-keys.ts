// SPDX-License-Identifier: Apache-2.0

/** First parts of cache keys that more than one feature touches. Each has one owner, all others may invalidate it. */
export const sharedKeys = {
  contentWriters: 'content-writers',
  productProfile: 'product-profile',
  projects: 'projects',
  providerSettings: 'provider-settings',
  providers: 'providers',
  run: 'run',
  schedules: 'schedules',
  usage: 'usage',
  watchlist: 'watchlist',
  workspaceChoice: 'workspace-choice',
} as const;
export type SharedKey = keyof typeof sharedKeys;

/** Read by the frame itself, so no feature can own them. */
export const keysOfTheFrame: readonly SharedKey[] = ['projects', 'workspaceChoice'];
