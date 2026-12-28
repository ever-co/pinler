// SPDX-License-Identifier: Apache-2.0
import { allows, type FeatureRoute, type HeadingAction, type Placed, type Viewer } from '@ever-pinler/contract-feature';

/** Whether this person can start what an area offers: the page behind it opens for them. */
export function startsHere(routes: readonly Placed<FeatureRoute>[], action: HeadingAction, viewer: Viewer): boolean {
  const path = `/projects/:project/${action.section}`;
  const page = routes.find(({ entry }) => entry.path === path);
  return allows(page?.entry.when, viewer);
}
