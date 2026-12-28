// SPDX-License-Identifier: Apache-2.0
// The addresses the frame answers itself. The routes of the app and the list for the server are both made from them.
// The contract holds them, so that it can refuse a feature that wants one of them.
import { type Composition, homeSection } from '@ever-pinler/contract-feature';

export { changingPart, preferencesPath, settingsPath, startPaths } from '@ever-pinler/contract-feature';

export const isHome = ({ entry }: Composition['routes'][number]) => entry.section === homeSection;

/** The address that opens the side panel over the home section. */
export function panelPath({ sidePanel }: Composition): string | undefined {
  return sidePanel && `/projects/:project/${sidePanel.entry.section}`;
}
