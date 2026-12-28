// SPDX-License-Identifier: Apache-2.0
// The App Launcher of the Ever apps: the Ever mark, the grid icon of the top bar or the rail opens the list of the Ever
// apps this installation links to, each a plain link in this tab, and "Add" to add one's own apps in Ever Platform.
// Ported from Ever Platform (`ever-co/platform`, `packages/shell/app-shell/src/BuiltInLauncher.tsx` at 26429b81).
import { Icon, Link, LinkMenu, type LinkMenuEntry } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { createMemo, For, Show } from 'solid-js';
import { useSession } from '../session.tsx';
import { text } from '../texts/texts.ts';
import { addAppHref, type EverAppRow, everAppRows } from './ever-apps.ts';

/** The rows of the launcher and its "Add", or nothing when the installation links to no other Ever app. */
export function useEverApps() {
  const session = useSession();
  return createMemo(() => {
    const links = session.boot().everApps;
    const rows = everAppRows(links);
    if (!rows) return undefined;
    return { rows, add: addAppHref(links) };
  });
}

const entryOf = (row: EverAppRow): LinkMenuEntry => ({
  id: row.id,
  label: text(row.name),
  line: text(row.line),
  picture: row.logo,
  href: row.href,
});

export function AppLauncher(props: { trigger: JSX.Element; triggerClass?: string; placement?: 'bottom-start' | 'bottom-end' }) {
  const apps = useEverApps();
  return (
    <Show when={apps()}>
      {(found) => (
        <LinkMenu
          label={text('appsTrigger')}
          trigger={props.trigger}
          triggerClass={props.triggerClass}
          title={text('apps')}
          here={text('appsHere')}
          placement={props.placement}
          entries={found().rows.map(entryOf)}
          more={found().add ? [{ id: 'add', label: text('appsAdd'), title: text('appsAddLabel'), href: found().add }] : []}
        />
      )}
    </Show>
  );
}

/** The launcher as a rail of the apps, left of the sidebar: one tile per app, its name as the tooltip. */
export function AppRail() {
  const apps = useEverApps();
  return (
    <Show when={apps()}>
      {(found) => (
        <nav class="app-rail" aria-label={text('apps')}>
          <Link href="/" class="app-rail-mark" aria-label={text('product')}>
            <img src="/icon.svg" alt="" width="28" height="29" class="ever-mark" />
          </Link>
          <For each={found().rows}>
            {(row) => (
              <Show
                when={row.href}
                fallback={
                  <span class="app-rail-tile" aria-current="page" title={text(row.name)}>
                    <img src={row.logo} alt={text(row.name)} width="24" height="24" />
                  </span>
                }
              >
                {(href) => (
                  <a class="app-rail-tile" href={href()} title={text(row.name)}>
                    <img src={row.logo} alt={text(row.name)} width="24" height="24" />
                  </a>
                )}
              </Show>
            )}
          </For>
          <Show when={found().add}>
            {(add) => (
              <a class="app-rail-tile" href={add()} title={text('appsAddLabel')} aria-label={text('appsAddLabel')}>
                <Icon name="circle-plus" />
              </a>
            )}
          </Show>
        </nav>
      )}
    </Show>
  );
}
