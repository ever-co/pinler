// SPDX-License-Identifier: Apache-2.0
import { labelOf, type Viewer } from '@ever-pinler/contract-feature';
import { Icon, type IconName, Link, LinkLayer, SourceDownload } from '@ever-pinler/kit-ui';
import { useLocation } from '@solidjs/router';
import { createMemo, For, Show } from 'solid-js';
import { preferencesPath } from '../addresses.ts';
import { useSession } from '../session.tsx';
import { text } from '../texts/texts.ts';
import { accountLinksFor, standingOf } from './account-rules.ts';
import styles from './foot-menu.module.css';
import { createNext } from './next.ts';
import { createWorkspaceChoice, WorkspaceSwitcher } from './workspace-switcher.tsx';

export interface FootMenuProps {
  viewer: Viewer;
  onKeys: () => void;
  onSignOut?: () => void;
}

/** One menu for what belongs to no project: the workspaces, their pages, the preferences, the source and signing out. */
export function FootMenu(props: FootMenuProps) {
  const session = useSession();
  const location = useLocation();
  const workspaces = createWorkspaceChoice(() => props.viewer.credential === 'account' && !props.viewer.visitor);
  const pages = createMemo<{ to: string; label: string; icon: IconName }[]>(() => {
    const links = accountLinksFor(session.features().accountLinks, props.viewer).map(({ feature, entry }) => ({
      to: entry.to,
      label: labelOf(feature, entry.label),
      icon: entry.icon,
    }));
    return [...links, { to: preferencesPath, label: text('preferences'), icon: 'palette' }];
  });
  // The list of keys gives the focus back to where it was. So it opens once this menu is closed.
  const next = createNext();
  const isOpen = (address: string) => location.pathname === address || location.pathname.startsWith(`${address}/`);
  return (
    <LinkLayer
      label={text('footMenu')}
      placement="top-start"
      triggerClass="foot-menu"
      onClosed={next.run}
      trigger={
        <>
          <Icon name="settings" />
          <span class="spoken">{text('footMenu')}: </span>
          <span>
            <span>{workspaces.name()}</span> <small>{text(standingOf(props.viewer))}</small>
          </span>
          <Icon name="chevrons-up-down" />
        </>
      }
    >
      <WorkspaceSwitcher of={workspaces} />
      <ul class={styles.rows}>
        <For each={pages()}>
          {(page) => (
            <li>
              <Link href={page.to} class={styles.row} aria-current={isOpen(page.to) ? 'page' : undefined}>
                <Icon name={page.icon} />
                {page.label}
              </Link>
            </li>
          )}
        </For>
        <li>
          <button type="button" class={styles.row} onClick={() => next.keep(props.onKeys)}>
            <Icon name="keyboard" />
            {text('keys')}
          </button>
        </li>
      </ul>
      <Show when={session.boot().sourceOffer || props.onSignOut}>
        <ul class={styles.rows}>
          <Show when={session.boot().sourceOffer}>
            <li>
              <SourceDownload offered class={styles.row} icon="arrow-down-to-line" />
            </li>
          </Show>
          <Show when={props.onSignOut}>
            {(signOut) => (
              <li>
                <button type="button" class={styles.row} onClick={() => signOut()()}>
                  <Icon name="log-out" />
                  {text('disconnect')}
                </button>
              </li>
            )}
          </Show>
        </ul>
      </Show>
    </LinkLayer>
  );
}
