// SPDX-License-Identifier: Apache-2.0
import {
  type Composition,
  type FeatureRoute,
  homeSection,
  labelOf,
  type Placed,
  type SectionRoute,
} from '@ever-pinler/contract-feature';
import { useParams, useRouteMatches } from '@solidjs/router';
import { createMemo } from 'solid-js';
import { text } from './texts/texts.ts';

/** What an address opens. The router carries it beside each route. */
export type Target =
  | { kind: 'screen'; placed: Placed<FeatureRoute> }
  /** The home section, under its own address and under the ones that name no section or only the side panel. */
  | { kind: 'home'; placed?: Placed<FeatureRoute>; panelPath?: string }
  | { kind: 'settings' }
  | { kind: 'preferences' };

declare module '@solidjs/router' {
  interface RouteInfo {
    target?: Target;
  }
}

export interface Place {
  target(): Target | undefined;
  /** The project id in the address. `new` stands for a project that does not exist yet. */
  projectId(): string | undefined;
  section(): string | undefined;
  /** True at the address that opens the side panel over the home section. */
  opensPanel(): boolean;
  /** False when the feature behind the address is switched off for this workspace. */
  isThere(features: Composition): boolean;
  /** How the page stands to projects: the one in the address, the first one, or none. */
  project(): 'address' | 'first' | 'none';
  title(): string;
}

export function sectionOf(route: FeatureRoute): route is SectionRoute {
  return route.section !== undefined;
}

function targetSection(target: Target | undefined): string | undefined {
  if (target?.kind === 'home') return homeSection;
  if (target?.kind !== 'screen') return undefined;
  const { entry } = target.placed;
  if (sectionOf(entry)) return entry.section;
  if (entry.frame === 'workspace') return entry.marks;
  return undefined;
}

function targetProject(target: Target | undefined) {
  if (target?.kind === 'settings' || target?.kind === 'preferences') return 'none';
  if (target?.kind !== 'screen') return 'address';
  const { entry } = target.placed;
  if (sectionOf(entry) || entry.frame !== 'workspace') return 'address';
  return entry.project;
}

function targetTitle(target: Target | undefined): string {
  if (target?.kind === 'settings') return text('settings');
  if (target?.kind === 'preferences') return text('preferences');
  if (target?.placed) return labelOf(target.placed.feature, target.placed.entry.title);
  return text('overview');
}

/** Where the person is. */
export function usePlace(): Place {
  const matches = useRouteMatches();
  const params = useParams();
  const target = createMemo(() => matches().at(-1)?.route.info?.target);
  const path = () => matches().at(-1)?.route.originalPath;
  const opensPanel = () => {
    const open = target();
    return open?.kind === 'home' && open.panelPath === path();
  };
  function isThere(features: Composition) {
    const open = target();
    if (!open) return false;
    if (open.kind === 'settings') return features.settingsSections.length > 0;
    if (open.kind === 'preferences') return true;
    if (opensPanel()) return features.sidePanel !== undefined;
    const isUnnamedHome = open.kind === 'home' && open.placed?.entry.path !== path();
    return isUnnamedHome || isSwitchedOn(open.placed, features);
  }
  return {
    opensPanel,
    isThere,
    target,
    projectId: () => params.project,
    section: () => targetSection(target()),
    project: () => targetProject(target()),
    title: () => targetTitle(target()),
  };
}

/** True when the feature that brought the route is switched on for this workspace. */
export function isSwitchedOn(placed: Placed<FeatureRoute> | undefined, features: Composition): boolean {
  return features.routes.some(({ entry }) => entry === placed?.entry);
}
