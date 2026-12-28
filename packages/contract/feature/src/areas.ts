// SPDX-License-Identifier: Apache-2.0
// An area is one entry of the menu, and its pages stand as tabs above it. Several features can fill one area without
// knowing of each other: the area lists its tabs, and a feature fills one by its id.
import type { Placed } from './compose.ts';
import { allows, type Condition, type Viewer } from './condition.ts';
import type { AreaGroup, AreaId, TabPlace } from './positions.ts';

/** An entry of the menu in areas. What the menu calls the area and the tab stands in the texts of the shell. */
export type AreaEntry = TabPlace & {
  /** The section of the feature that holds the page. */
  section: string;
  /** The address of the page below its section: `/issues`. Without it the tab opens the section itself. */
  path?: `/${string}`;
  /** The names after `?` in the open address that the link to this tab takes along. */
  keeps?: readonly string[];
};

export interface PlacedTab extends Placed<AreaEntry> {
  /** Its address below the project: `/audit-history/issues`. */
  address: string;
  /** For whom its page is there. */
  when?: Condition;
}

/** An area that at least one feature fills, with the tabs that are there. */
export interface PlacedArea {
  id: AreaId;
  group: AreaGroup;
  tabs: readonly PlacedTab[];
}

/** The areas as one person may open them: without the tabs whose page is not for them, and without an area that has none left. */
export function areasFor(areas: readonly PlacedArea[], viewer: Viewer): PlacedArea[] {
  return areas.flatMap((area): PlacedArea[] => {
    const tabs = area.tabs.filter(({ when }) => allows(when, viewer));
    return tabs.length > 0 ? [{ ...area, tabs }] : [];
  });
}
