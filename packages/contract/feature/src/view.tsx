// SPDX-License-Identifier: Apache-2.0
// What a screen needs while it is drawn: who looks at it, the open project, and the places other features fill.
import { BrokenPart } from '@ever-pinler/kit-ui';
import type { Project } from '@ever-pinler/runtime-api-client';
import type { Boot } from '@ever-pinler/runtime-web-client';
import type { JSX } from '@solidjs/web';
import { createContext, Errored, For, Loading, lazy, untrack, useContext } from 'solid-js';
import type { Composition, Placed } from './compose.ts';
import { allows, type Viewer } from './condition.ts';
import type { Feature, Load, OverviewCardProps, ReportToolProps } from './feature.ts';
import type { AreaGroup } from './positions.ts';
import type { SectionProps } from './props.ts';

/** What the frame tells every screen inside it. */
export interface Frame {
  viewer(): Viewer;
  /** What the server knows about the session: a visitor's last day, the demo, the modules. */
  boot(): Boot;
  /** The features that are switched on for this workspace. */
  features(): Composition;
  project(): Project | undefined;
  /** The address of the open project, or an empty text. */
  base(): string;
  /** What the menu calls a group of areas. The first one has no name. */
  groupName(group: AreaGroup): string | undefined;
  /** Ends the session and opens the address the server names. A failure shows in the frame. */
  signOut(): void;
  /** Reads again what the server knows about the session, for example after a module was switched. */
  refresh(): Promise<void>;
}

export const FrameContext = createContext<Frame>();

export function useFrame(): Frame {
  return useContext(FrameContext);
}

const screens = new WeakMap<object, (props: never) => JSX.Element>();

/** The component behind a `Load`, with the texts of its feature. The same `Load` always gives the same component. */
export function screenOf<Props>(feature: Feature, load: Load<Props>): (props: Props) => JSX.Element {
  const known = screens.get(load);
  if (known) return known as (props: Props) => JSX.Element;
  const screen = lazy(async () => {
    const [module] = await Promise.all([load(), ...(feature.texts ?? []).map((texts) => texts.load())]);
    return module;
  });
  screens.set(load, screen as (props: never) => JSX.Element);
  return screen;
}

/** Keeps a failure inside: the part says that it could not be shown, and everything around it goes on. */
export function Part(props: { children: JSX.Element; waiting?: JSX.Element }) {
  return (
    <Errored fallback={(_error, reset) => <BrokenPart onRetry={reset} />}>
      <Loading fallback={props.waiting}>{props.children}</Loading>
    </Errored>
  );
}

/** What each place hands to the views other features put there. */
interface PlaceProps {
  banners: object;
  overviewCards: OverviewCardProps;
  homeBlocks: SectionProps;
  portfolioBlocks: object;
  providerSections: object;
  reportTools: ReportToolProps;
}

type PlaceName = keyof PlaceProps;
type AnyEntry = Placed<{ when?: Parameters<typeof allows>[0]; view: Load<never> }>;

/** The views other features bring to this place, in their order, each one on its own. */
export function Slot<Name extends PlaceName>(props: { name: Name; given: PlaceProps[Name] }) {
  const frame = useFrame();
  const entries = () => {
    const placed = frame.features()[props.name] as readonly AnyEntry[];
    return placed.filter(({ entry }) => allows(entry.when, frame.viewer()));
  };
  // Keyed by the loader: a change of modules makes new entries around the same views, and what is open stays open.
  return (
    <For each={entries()} keyed={({ entry }) => entry.view}>
      {(placed) => {
        const { feature, entry } = untrack(placed);
        const View = screenOf(feature, entry.view as Load<PlaceProps[Name]>);
        return (
          <Part>
            <View {...props.given} />
          </Part>
        );
      }}
    </For>
  );
}

export { createMayChange, ForEditors, ForOwners } from './for-role.tsx';
export type { ReadShared } from './shared-reader.ts';
export { SharedPage } from './shared.tsx';
