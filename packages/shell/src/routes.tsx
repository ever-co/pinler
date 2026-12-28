// SPDX-License-Identifier: Apache-2.0
import type { Composition, FeatureRoute, Load, Placed } from '@ever-pinler/contract-feature';
import { screenOf, useFrame } from '@ever-pinler/contract-feature/view';
import type { Project } from '@ever-pinler/runtime-api-client';
import type { RouteDefinition, RouteSectionProps } from '@solidjs/router';
import { createMemo, Show } from 'solid-js';
import { changingPart, isHome, panelPath, preferencesPath, settingsPath, startPaths } from './addresses.ts';
import { MissingPage } from './pages/missing.tsx';
import { PreferencesPage } from './pages/preferences.tsx';
import { SettingsPage } from './pages/settings.tsx';
import { isSwitchedOn, sectionOf, type Target } from './place.ts';

const identifier = new RegExp(`^${changingPart}$`);

function filtersFor(path: string) {
  const names = path.match(/:\w+/g) ?? [];
  return Object.fromEntries(names.map((name) => [name.slice(1), identifier]));
}

/** A section, built anew when the project or another part of its address changes. */
function SectionScreen(props: { placed: Placed<FeatureRoute>; params: Record<string, string | undefined> }) {
  const frame = useFrame();
  const identity = createMemo(() => {
    const project = frame.project();
    if (!project) return undefined;
    return JSON.stringify({ ...props.params, project: project.id });
  });
  return (
    <Show when={identity()} keyed>
      {(_identity) => {
        const { feature, entry } = props.placed;
        if (!sectionOf(entry)) return null;
        const Screen = screenOf(feature, entry.screen);
        return <Screen project={frame.project() as Project} base={frame.base()} />;
      }}
    </Show>
  );
}

function PageScreen(props: { placed: Placed<FeatureRoute> }) {
  const { feature, entry } = props.placed;
  const Screen = screenOf(feature, entry.screen as Load<object>);
  return <Screen />;
}

function toRoute(placed: Placed<FeatureRoute>): RouteDefinition {
  const { path } = placed.entry;
  const target: Target = { kind: 'screen', placed };
  const isSection = sectionOf(placed.entry);
  return {
    path,
    matchFilters: filtersFor(path),
    info: { target },
    component: (props: RouteSectionProps) => (
      <Show when={isSection} fallback={<PageScreen placed={placed} />}>
        <SectionScreen placed={placed} params={props.params} />
      </Show>
    ),
  };
}

/** The home section drawn where its feature is switched on. Without it, the frame around it is still there. */
function HomeScreen(props: { placed?: Placed<FeatureRoute>; params: RouteSectionProps['params'] }) {
  const frame = useFrame();
  const shown = () => {
    if (!isSwitchedOn(props.placed, frame.features())) return undefined;
    return props.placed;
  };
  return <Show when={shown()}>{(placed) => <SectionScreen placed={placed()} params={props.params} />}</Show>;
}

/**
 * The start, a project without a section, the home section and the address of the side panel are one route. So a person
 * who moves between them keeps what they typed.
 */
function homeRoute(composition: Composition): RouteDefinition {
  const placed = composition.routes.find(isHome);
  const target: Target = { kind: 'home', placed, panelPath: panelPath(composition) };
  const named = [placed?.entry.path, target.panelPath].filter((path) => path !== undefined);
  return {
    path: [...startPaths, ...named],
    matchFilters: { project: identifier },
    info: { target },
    component: (props: RouteSectionProps) => <HomeScreen placed={placed} params={props.params} />,
  };
}

/** One route for every address the features answer, and the few the frame answers itself. */
export function routesOf(composition: Composition): RouteDefinition[] {
  const settings: Target = { kind: 'settings' };
  return [
    homeRoute(composition),
    ...composition.routes.filter((placed) => !isHome(placed)).map(toRoute),
    {
      path: `${settingsPath}/:part?`,
      matchFilters: { part: identifier },
      info: { target: settings },
      component: (props: RouteSectionProps) => <SettingsPage part={props.params.part} />,
    },
    { path: preferencesPath, info: { target: { kind: 'preferences' } satisfies Target }, component: PreferencesPage },
    { path: '*', component: MissingPage },
  ];
}
