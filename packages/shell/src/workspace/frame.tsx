// SPDX-License-Identifier: Apache-2.0
import type { Viewer } from '@ever-pinler/contract-feature';
import { FrameContext, Slot } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Icon, Link, narrowFrame, ThemeToggle } from '@ever-pinler/kit-ui';
import { endSession } from '@ever-pinler/runtime-web-client';
import type { JSX } from '@solidjs/web';
import { createSignal, Loading, onSettled, Show } from 'solid-js';
import { useSession } from '../session.tsx';
import { groupName } from '../texts/areas.ts';
import { text } from '../texts/texts.ts';
import { AppLauncher, AppRail, useEverApps } from './app-launcher.tsx';
import { CommandPalette, SearchButton, usePaletteItems } from './command-palette.tsx';
import { WorkspaceContent } from './content.tsx';
import { ElsewhereNotice } from './elsewhere.tsx';
import { Crumb, PageHeading } from './heading.tsx';
import { createKeys, KeyDialog } from './keys.tsx';
import { effectivePlacement, launcherPlacement } from './launcher-placement.ts';
import { PanelButton } from './navigation.tsx';
import { isApplePlatform, isPaletteShortcut, shortcutLabel } from './palette-search.ts';
import { WorkspacePanel } from './side-panel.tsx';
import { SidebarContent } from './sidebar.tsx';
import { createWorkspace } from './state.ts';
import { AreaTabs } from './tabs.tsx';
import { TopRow } from './top-row.tsx';

/** Everything around a page of a signed-in person. */
export function WorkspaceFrame(props: { viewer: Viewer; children: JSX.Element }) {
  let launcher: HTMLElement | undefined;
  const session = useSession();
  const workspace = createWorkspace(() => launcher?.focus());
  const [signOutError, setSignOutError] = createSignal<unknown>(null);
  // A visitor would lose their workspace, and a local owner could not get back in without the app or the command.
  const canSignOut = () => props.viewer.credential !== 'local' && !props.viewer.visitor;

  async function signOut() {
    try {
      window.location.assign(await endSession());
    } catch (cause) {
      setSignOutError(cause);
    }
  }
  const apps = useEverApps();
  const narrow = window.matchMedia(narrowFrame);
  const [wide, setWide] = createSignal(!narrow.matches);
  onSettled(() => {
    const read = () => setWide(!narrow.matches);
    narrow.addEventListener('change', read);
    return () => narrow.removeEventListener('change', read);
  });
  const placement = () => (apps() ? effectivePlacement(launcherPlacement(), wide()) : undefined);
  const [searching, setSearching] = createSignal(false);
  const [shortcut, setShortcut] = createSignal(shortcutLabel(false));
  const paletteItems = usePaletteItems({
    workspace,
    get viewer() {
      return props.viewer;
    },
  });
  onSettled(() => {
    setShortcut(shortcutLabel(isApplePlatform(navigator.platform)));
    const onKey = (event: KeyboardEvent) => {
      if (!isPaletteShortcut(event)) return;
      event.preventDefault();
      setSearching(true);
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  });
  const keys = createKeys(workspace);
  const mark = () => <img src="/icon.svg" alt="" width="28" height="29" class="ever-mark" />;
  const markOfSidebar = () => (
    <Show
      when={placement() === 'sidebar'}
      fallback={
        <Show when={placement() !== 'rail'}>
          <Link href="/" class="wordmark" aria-label={text('product')}>
            {mark()}
          </Link>
        </Show>
      }
    >
      <AppLauncher trigger={mark()} triggerClass="wordmark" />
    </Show>
  );
  const search = () => <SearchButton shortcut={shortcut()} onOpen={() => setSearching(true)} />;
  const leave = () => (canSignOut() ? () => void signOut() : undefined);
  const keepLauncher = (element: HTMLElement) => {
    launcher = element;
  };
  const frame = {
    viewer: () => props.viewer,
    boot: session.boot,
    features: session.features,
    project: workspace.project,
    base: workspace.base,
    groupName,
    signOut: () => void signOut(),
    refresh: session.refresh,
  };
  return (
    <FrameContext value={frame}>
      <div class={['app-shell', `chat-${workspace.panelPlace()}`, { 'with-rail': placement() === 'rail' }]}>
        <a href="#content" class="skip">
          {text('skip')}
        </a>
        <Show
          when={wide()}
          fallback={
            <TopRow
              workspace={workspace}
              viewer={props.viewer}
              mark={markOfSidebar()}
              search={search()}
              launcher={keepLauncher}
              onKeys={() => keys.setListed(true)}
              onSignOut={leave()}
            />
          }
        >
          <aside class="sidebar">
            <SidebarContent
              workspace={workspace}
              viewer={props.viewer}
              mark={markOfSidebar()}
              first={<PanelButton workspace={workspace} launcher={keepLauncher} />}
              onKeys={() => keys.setListed(true)}
              onSignOut={leave()}
            />
          </aside>
        </Show>
        <Show when={placement() === 'rail'}>
          <AppRail />
        </Show>
        <WorkspacePanel workspace={workspace} viewer={props.viewer} />
        <div class="page-frame">
          <Show when={wide()}>
            <header class="topbar">
              <Crumb workspace={workspace} />
              <div class="topbar-tools">
                {search()}
                <ThemeToggle />
                <Show when={placement() === 'header'}>
                  <AppLauncher trigger={<Icon name="layout-grid" />} triggerClass="topbar-button" placement="bottom-end" />
                </Show>
              </div>
            </header>
          </Show>
          <main id="content" class="content">
            <Show when={session.isElsewhere()}>
              <ElsewhereNotice />
            </Show>
            <Slot name="banners" given={{}} />
            <PageHeading workspace={workspace} viewer={props.viewer} />
            <ErrorMessage error={workspace.projects.error() || signOutError()} />
            <AreaTabs workspace={workspace} />
            <Loading>
              <WorkspaceContent workspace={workspace}>{props.children}</WorkspaceContent>
            </Loading>
          </main>
        </div>
        <CommandPalette open={searching()} onOpenChange={setSearching} items={paletteItems()} />
        <KeyDialog
          workspace={workspace}
          isApple={isApplePlatform(navigator.platform)}
          open={keys.listed()}
          onOpenChange={keys.setListed}
        />
      </div>
    </FrameContext>
  );
}
