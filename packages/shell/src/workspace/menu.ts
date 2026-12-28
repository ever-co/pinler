// SPDX-License-Identifier: Apache-2.0
// What the menu of a project shows: one entry per area, in groups. The server does not keep a menu per project yet, so
// every area somebody fills is there.
import { type AreaGroup, type AreaId, areaGroups, type PlacedArea } from '@ever-pinler/contract-feature';
import { areaTexts, groupName } from '../texts/areas.ts';

/** With more entries than this, what a person sets up once starts folded. */
const calmMenu = 12;

/** The groups a person folded or opened by hand. */
export type Folds = Readonly<Partial<Record<AreaGroup, boolean>>>;

export interface MenuEntry {
  id: AreaId;
  name: string;
  /** Where it leads below the project: to the first page of the area. */
  address: string;
}

export interface MenuGroup {
  id: AreaGroup;
  /** The first group has none. */
  name: string | undefined;
  entries: readonly MenuEntry[];
  /** False for the first group, and for the one that holds the open page. */
  canFold: boolean;
  isFolded: boolean;
}

function entryOf({ id, tabs }: PlacedArea): MenuEntry[] {
  const [first] = tabs;
  return first ? [{ id, name: areaTexts[id].name, address: first.address }] : [];
}

/** The groups that hold an entry, in the order of the contract. */
export function menuOf(areas: readonly PlacedArea[], open: AreaId | undefined, folds: Folds): MenuGroup[] {
  return areaGroups.flatMap(({ id }): MenuGroup[] => {
    const own = areas.filter(({ group }) => group === id);
    if (own.length === 0) return [];
    const canFold = id !== 'start' && own.every((area) => area.id !== open);
    const startsFolded = id === 'setup' && areas.length > calmMenu;
    return [
      {
        id,
        name: groupName(id),
        entries: own.flatMap(entryOf),
        canFold,
        isFolded: canFold && (folds[id] ?? startsFolded),
      },
    ];
  });
}
