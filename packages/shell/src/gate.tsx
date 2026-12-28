// SPDX-License-Identifier: Apache-2.0
import { allows, type FeatureRoute, missingRole, type Viewer } from '@ever-pinler/contract-feature';
import { screenOf } from '@ever-pinler/contract-feature/view';
import { Empty } from '@ever-pinler/kit-ui';
import { DataScope } from '@ever-pinler/runtime-data';
import type { JSX } from '@solidjs/web';
import { createMemo, Loading, Match, Show, Switch } from 'solid-js';
import { Navigate } from './navigate.tsx';
import { LaunchPage } from './pages/launch.tsx';
import { MissingPage } from './pages/missing.tsx';
import { type Refusal, Refused, RefusedAlone } from './pages/refused.tsx';
import { type Target, usePlace } from './place.ts';
import { useSession } from './session.tsx';
import { text } from './texts/texts.ts';
import { partName } from './workspace/crumb.ts';
import { WorkspaceFrame } from './workspace/frame.tsx';

/** What stands behind an address for this person: a way elsewhere, or a page with or without the frame. */
type Door = 'missing' | 'sign-in' | 'to-start' | { frame: 'workspace' | 'none'; refusal?: Refusal };

const isAccountPage = (route: FeatureRoute) =>
  route.frame === 'workspace' && route.section === undefined && route.access === 'account';

const routeOf = (target: Target) => (target.kind === 'screen' ? target.placed.entry : undefined);

const frameOf = (route: FeatureRoute | undefined) => (route === undefined || route.frame === 'workspace' ? 'workspace' : 'none');

function doorFor(target: Target, viewer: Viewer | undefined): Door {
  const route = routeOf(target);
  const frame = frameOf(route);
  if (route && frame === 'none' && 'access' in route && route.access === 'public') return { frame };
  if (!viewer) return 'sign-in';
  if (route && isAccountPage(route)) {
    if (viewer.credential !== 'account') return 'to-start';
    // A visitor signs up or signs in here, and the work they started moves into that account.
    if (viewer.visitor) return 'sign-in';
  }
  return allows(route?.when, viewer) ? { frame } : doorOfRole(route, viewer);
}

/** A person reads which role a page needs. Whoever is kept out by anything else reads nothing about the page. */
function doorOfRole(route: FeatureRoute | undefined, viewer: Viewer): Door {
  const role = missingRole(route?.when, viewer);
  return role ? { frame: frameOf(route), refusal: { state: 'not_your_role', role } } : 'missing';
}

/** For an address of this build whose module is off or left out. Without a session it opens nothing. */
function doorWithoutFeature(target: Target, viewer: Viewer | undefined, refusal: Refusal): Door {
  const route = routeOf(target);
  if (!viewer) return 'missing';
  return allows(route?.when, viewer) ? { frame: frameOf(route), refusal } : doorOfRole(route, viewer);
}

function SignInScreen() {
  const session = useSession();
  return (
    <Show
      when={session.features().signInScreen?.entry}
      keyed
      fallback={
        <main id="content" class="center-page">
          <Empty title={text('noSignIn')} />
        </main>
      }
    >
      {(load) => {
        const feature = session.features().signInScreen?.feature;
        if (!feature) return null;
        const Screen = screenOf(feature, load);
        return (
          <Screen
            signIn={session.boot().signIn}
            sourceOffer={session.boot().sourceOffer}
            onSignedIn={session.enter}
          />
        );
      }}
    </Show>
  );
}

/**
 * Decides at the door who sees what. The shape of the address comes first, so a wrong one opens nothing for anyone.
 * A person without a session signs in at the address they asked for and is there afterwards. Each side of the door
 * keeps its own data, so nothing one person read is there for the next.
 */
export function Gate(props: { children: JSX.Element }) {
  const session = useSession();
  const place = usePlace();
  const door = createMemo((): Door => {
    const target = place.target();
    if (!target) return 'missing';
    const viewer = session.viewer();
    if (place.isThere(session.features())) return doorFor(target, viewer);
    if (session.isSwitchedOff(place.isThere)) return doorWithoutFeature(target, viewer, { state: 'off_workspace' });
    const name = partName(session.built.areas, place.section()) ?? place.title();
    return doorWithoutFeature(target, viewer, { state: 'not_installed', name });
  });
  const opened = (frame: 'workspace' | 'none') => {
    const open = door();
    return typeof open === 'object' && open.frame === frame ? open : undefined;
  };
  // The frame stays where it is when the module of the open page goes off, and so does the chat in it.
  const viewerInFrame = createMemo(() => (opened('workspace') ? session.viewer() : undefined));
  return (
    <Switch fallback={<MissingPage />}>
      <Match when={door() === 'sign-in'}>
        <DataScope>
          <Loading>
            <Show when={session.boot().signIn.launchAddress} fallback={<SignInScreen />}>
              <LaunchPage />
            </Show>
          </Loading>
        </DataScope>
      </Match>
      <Match when={door() === 'to-start'}>
        <Navigate to="/" />
      </Match>
      <Match when={viewerInFrame()}>
        {(viewer) => (
          <DataScope>
            <WorkspaceFrame viewer={viewer()}>
              <Show when={opened('workspace')?.refusal} fallback={props.children}>
                {(refusal) => <Refused refusal={refusal()} viewer={viewer()} />}
              </Show>
            </WorkspaceFrame>
          </DataScope>
        )}
      </Match>
      <Match when={opened('none')?.refusal}>
        {(refusal) => <Show when={session.viewer()}>{(viewer) => <RefusedAlone refusal={refusal()} viewer={viewer()} />}</Show>}
      </Match>
      <Match when={opened('none')}>
        <DataScope outsideWorkspace>
          <Loading>{props.children}</Loading>
        </DataScope>
      </Match>
    </Switch>
  );
}
