// SPDX-License-Identifier: Apache-2.0
import { areasFor, type Composition, type PlacedArea, type Viewer, withModules } from '@ever-pinler/contract-feature';
import {
  openInWorkspace,
  whenMembershipEnds,
  whenModuleIsOff,
  whenSessionEnds,
  whenWorkspaceChanges,
  whenWorkspaceReturns,
} from '@ever-pinler/runtime-api-client';
import { type Boot, readBoot } from '@ever-pinler/runtime-web-client';
import { createContext, createMemo, createSignal, onSettled, useContext } from 'solid-js';

/** Who is signed in and what is switched on, as the server last said it. */
export interface Session {
  boot(): Boot;
  /** Nothing without a session. */
  viewer(): Viewer | undefined;
  features(): Composition;
  /** The areas of what is switched on, with the tabs this person may open. */
  areas(): readonly PlacedArea[];
  /** What the installation has, with the modules the workspace switched off. */
  installed(): Composition;
  /** Everything this build has, with what is switched off or left out. It names a page that cannot be opened. */
  built: Composition;
  /**
   * True when something is missing only because its module is switched off, so an owner can bring it back. A module the
   * operator left out of the installation is simply not there. `isThere` looks for it.
   */
  isSwitchedOff(isThere: (features: Composition) => boolean): boolean;
  /** Reads again what this page was opened with. It never moves the page into another workspace. */
  refresh(): Promise<void>;
  /** Opens the app for whoever signed in on this page, in the workspace that is theirs now. */
  enter(): Promise<void>;
  /** This browser works in another workspace now, so nothing this page asks for is answered until it is loaded again. */
  isElsewhere(): boolean;
}

export const SessionContext = createContext<Session>();

export function useSession(): Session {
  return useContext(SessionContext);
}

function viewerOf(boot: Boot): Viewer | undefined {
  if (boot.session === 'none') return undefined;
  const viewer: Viewer = {
    credential: boot.session,
    role: boot.member?.role ?? 'owner',
    visitor: boot.visitor !== undefined,
  };
  if (boot.demo) viewer.demoRole = boot.demo.role;
  return viewer;
}

/** Another tab chose another workspace, or somebody else signed in there. */
function isOfAnother(page: Boot, now: Boot): boolean {
  if (page.session === 'none' || now.session === 'none') return false;
  return page.workspace !== now.workspace;
}

// Pages are drawn anew for a new document, and one that says the same changes nothing.
const saysTheSame = (one: Boot, other: Boot) => JSON.stringify(one) === JSON.stringify(other);

export function createSession(first: Boot, everything: Composition): Session {
  const [boot, setBoot] = createSignal(first, { equals: saysTheSame });
  const [isElsewhere, setElsewhere] = createSignal(false);
  openInWorkspace(first.workspace);
  const features = createMemo(() => withModules(everything, boot().modules));
  const installed = createMemo(() => withModules(everything, [...boot().modules, ...boot().modulesOff]));
  const viewer = createMemo(() => viewerOf(boot()));
  const areas = createMemo(() => {
    const person = viewer();
    return person ? areasFor(features().areas, person) : [];
  });
  let reading: Promise<void> | undefined;

  function open(next: Boot) {
    openInWorkspace(next.workspace);
    setElsewhere(false);
    setBoot(next);
  }
  async function readAgain() {
    const next = await readBoot();
    if (isOfAnother(boot(), next)) setElsewhere(true);
    else open(next);
  }
  const enter = async () => open(await readBoot());
  // Several calls can learn at once that the session has ended. One question to the server is enough.
  function refresh() {
    reading ??= readAgain().finally(() => {
      reading = undefined;
    });
    return reading;
  }
  // When the server cannot be asked now, the call that failed shows its own error.
  const readAfterRefusal = () => void refresh().catch(() => undefined);
  onSettled(() => {
    const stops = [
      whenSessionEnds(readAfterRefusal),
      whenModuleIsOff(readAfterRefusal),
      whenWorkspaceChanges(() => setElsewhere(true)),
      whenWorkspaceReturns(() => setElsewhere(false)),
      // Nothing of the workspace can be read or saved any more. The app opens in the person's own.
      whenMembershipEnds(() => window.location.assign('/')),
    ];
    return () => {
      for (const stop of stops) stop();
    };
  });
  const isSwitchedOff = (isThere: (features: Composition) => boolean) => !isThere(features()) && isThere(installed());
  return { boot, viewer, features, areas, installed, built: everything, isSwitchedOff, refresh, enter, isElsewhere };
}
