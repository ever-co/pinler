// SPDX-License-Identifier: Apache-2.0
import { homeSection, type Viewer } from '@ever-pinler/contract-feature';
import { Drawer, Icon, ThemeToggle } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { useLocation } from '@solidjs/router';
import { createEffect, createSignal, Show } from 'solid-js';
import { useSession } from '../session.tsx';
import { areaTexts } from '../texts/areas.ts';
import { text } from '../texts/texts.ts';
import { closeOnBack } from './close-on-back.ts';
import { areaOf } from './crumb.ts';
import { PanelButton } from './navigation.tsx';
import { createNext } from './next.ts';
import { SidebarContent } from './sidebar.tsx';
import type { Workspace } from './state.ts';

export interface TopRowProps {
  workspace: Workspace;
  viewer: Viewer;
  /** The Ever mark, with the apps behind it where there are any. */
  mark: JSX.Element;
  search: JSX.Element;
  launcher: (element: HTMLElement) => void;
  onKeys: () => void;
  onSignOut?: () => void;
}

/** The frame on a narrow screen: one row with the open area, the search and the side panel. The area opens the menu. */
export function TopRow(props: TopRowProps) {
  const session = useSession();
  const location = useLocation();
  const [open, setOpen] = createSignal(false);
  const openArea = () => {
    if (!props.workspace.project()) return text('workspace');
    const area = areaOf(session.built.areas, props.workspace.place.section() ?? homeSection);
    return area ? areaTexts[area.id].name : props.workspace.title();
  };
  // The choice of a project leads to it, as a link does.
  createEffect(
    () => location.pathname,
    () => {
      setOpen(false);
    },
  );
  const layer = closeOnBack(open, () => setOpen(false));
  // Safari gives a button that is clicked no focus, and the menu gives the focus back to where it was.
  function openMenu(event: { currentTarget: HTMLElement }) {
    event.currentTarget.focus();
    setOpen(true);
  }
  // The list of keys gives the focus back to where it was. So it opens once the menu is closed.
  const next = createNext();
  function showKeys() {
    next.keep(props.onKeys);
    setOpen(false);
  }
  function signOut() {
    if (props.onSignOut) layer.closeThen(props.onSignOut);
  }
  return (
    <header class="top-row">
      <button
        type="button"
        class="menu-button"
        aria-haspopup="dialog"
        aria-expanded={open() ? 'true' : 'false'}
        onClick={openMenu}
      >
        <Icon name="menu" />
        <span class="spoken">{text('menu')}: </span>
        <span>{openArea()}</span>
      </button>
      {props.search}
      <Show when={props.workspace.project()}>
        <PanelButton workspace={props.workspace} launcher={props.launcher} />
      </Show>
      <Drawer
        title={text('menu')}
        closeLabel={text('closeMenu')}
        open={open()}
        onOpenChange={setOpen}
        onClosed={next.run}
        head={
          <>
            {props.mark}
            <ThemeToggle />
          </>
        }
      >
        <div class="sidebar">
          <SidebarContent
            workspace={props.workspace}
            viewer={props.viewer}
            onKeys={showKeys}
            onSignOut={props.onSignOut ? signOut : undefined}
          />
        </div>
      </Drawer>
    </header>
  );
}
