// SPDX-License-Identifier: Apache-2.0
import { getSubmissionsOverview } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';

/** The name of the report of all projects. It counts the entries and the campaign of each one, so a change to either marks it old. */
export const allProjectsKey = ['submissions', 'all-projects'] as const;

/** The projects of the workspace with their entries by stage and their campaigns, the newest first. */
export function readAllProjects() {
  return query(() => ({
    key: allProjectsKey,
    read: (signal) => getSubmissionsOverview({ query: { limit: 200 }, signal }),
  }));
}
