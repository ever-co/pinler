// SPDX-License-Identifier: Apache-2.0
import { allows, type Composition, type Viewer } from '@ever-pinler/contract-feature';

/** The links of the menu at the foot that are meant for this person. */
export function accountLinksFor(placed: Composition['accountLinks'], viewer: Viewer) {
  return placed.filter(({ entry }) => allows(entry.when, viewer));
}

/** The line under the name of the workspace: the role of a person, or how somebody without an account is here. */
export function standingOf(viewer: Viewer) {
  if (viewer.visitor) return 'withoutAccount';
  if (viewer.credential === 'key' && viewer.demoRole === undefined) return 'withKey';
  if (viewer.credential === 'local') return 'onThisComputer';
  return ({ owner: 'asOwner', editor: 'asEditor', viewer: 'asViewer' } as const)[viewer.role];
}
