// SPDX-License-Identifier: Apache-2.0
import { type AreaGroup, type AreaId, areaGroups, areaOrder, moduleAreas } from '@ever-pinler/contract-feature';
import type { Module } from '@ever-pinler/runtime-api-client/platform';

/** `behind` holds the modules that fill no area: they work behind every page. */
export type ModuleGroupId = AreaGroup | 'behind';

export interface ModuleGroup {
  id: ModuleGroupId;
  modules: readonly Module[];
}

const areas: Readonly<Partial<Record<string, AreaId>>> = moduleAreas;

function placeOf(module: Module): number {
  const area = areas[module.id];
  return area === undefined ? areaOrder.length : areaOrder.indexOf(area);
}

const isIn = (group: { areas: readonly AreaId[] }, { id }: Module) => group.areas.some((area) => area === areas[id]);

/** The modules in the order and the groups of the menu, each one once. */
export function inMenuOrder(modules: readonly Module[]): ModuleGroup[] {
  const ordered = modules.toSorted((one, other) => placeOf(one) - placeOf(other));
  const groups = areaGroups.map((group): ModuleGroup => ({ id: group.id, modules: ordered.filter((module) => isIn(group, module)) }));
  const behind = ordered.filter(({ id }) => areas[id] === undefined);
  return [...groups, { id: 'behind' as const, modules: behind }].filter((group) => group.modules.length > 0);
}
