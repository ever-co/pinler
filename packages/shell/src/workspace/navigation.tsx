// SPDX-License-Identifier: Apache-2.0
import type { AreaId } from '@ever-pinler/contract-feature';
import { homeSection, labelOf } from '@ever-pinler/contract-feature';
import { Icon, Link } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { createEffect, createMemo, createUniqueId, For, Show } from 'solid-js';
import { useSession } from '../session.tsx';
import { text } from '../texts/texts.ts';
import { iconOf } from './area-icons.ts';
import { areaOf } from './crumb.ts';
import { foldGroup, menuFolds } from './kept.ts';
import { type MenuGroup, menuOf } from './menu.ts';
import type { Workspace } from './state.ts';

/** How far a box has to scroll until it shows a stretch of its content. */
const distance = (from: number, to: number, start: number, end: number) => Math.min(from - start, Math.max(to - end, 0));

/** Moves the menu so that the open entry can be seen. Only the menu moves, never the page a person reads. */
function showOpen(menu: HTMLElement) {
  const open = menu.querySelector('[aria-current="page"]');
  if (!open) return;
  for (const box of [menu, menu.parentElement]) {
    if (!box) continue;
    const entry = open.getBoundingClientRect();
    const room = box.getBoundingClientRect();
    // The menu at the foot covers what its box keeps free there.
    const covered = Number.parseFloat(getComputedStyle(box).scrollPaddingBlockEnd) || 0;
    box.scrollTop += distance(entry.top, entry.bottom, room.top, room.bottom - covered);
    box.scrollLeft += distance(entry.left, entry.right, room.left, room.right);
  }
}

/** The areas of one group under its name. The name folds them away, unless the open page is among them. */
function Group(props: { group: MenuGroup; base: string; open: AreaId | undefined }) {
  const listId = createUniqueId();
  return (
    <>
      <Show when={props.group.name}>
        {(name) => (
          <Show when={props.group.canFold} fallback={<p class="nav-group">{name()}</p>}>
            <button
              type="button"
              class="nav-group"
              aria-expanded={props.group.isFolded ? 'false' : 'true'}
              aria-controls={listId}
              onClick={() => foldGroup(props.group.id, !props.group.isFolded)}
            >
              {name()}
              <Icon name="chevron-right" />
              <Show when={props.group.isFolded}>
                <small>{text('entries', { count: props.group.entries.length })}</small>
              </Show>
            </button>
          </Show>
        )}
      </Show>
      <ul id={listId} aria-label={props.group.name}>
        <For each={props.group.entries} keyed={({ id }) => id}>
          {(entry) => (
            <li>
              <Link href={`${props.base}${entry().address}`} aria-current={props.open === entry().id ? 'page' : undefined}>
                <Icon name={iconOf(entry().id)} />
                {entry().name}
              </Link>
            </li>
          )}
        </For>
      </ul>
    </>
  );
}

/** The button that opens and closes the side panel of the project, by the name of the panel. */
export function PanelButton(props: { workspace: Workspace; launcher: (element: HTMLElement) => void }) {
  const session = useSession();
  const isPanelOpen = () => props.workspace.panelPlace() !== 'closed';
  function togglePanel() {
    if (isPanelOpen()) props.workspace.movePanel('closed');
    else props.workspace.openPanel();
  }
  return (
    <Show when={session.features().sidePanel}>
      {(panel) => (
        <button
          ref={props.launcher}
          type="button"
          class="assistant-entry"
          aria-expanded={isPanelOpen() ? 'true' : 'false'}
          aria-controls={panel().entry.elementId}
          onClick={togglePanel}
        >
          <Icon name={panel().entry.icon} />
          <span class="frame-label">{labelOf(panel().feature, panel().entry.label)}</span>
        </button>
      )}
    </Show>
  );
}

/** What stands before the areas, and the areas of the open project in their groups. */
export function ProjectNavigation(props: { workspace: Workspace; children?: JSX.Element }) {
  let menu: HTMLElement | undefined;
  const session = useSession();
  const section = () => props.workspace.place.section() ?? homeSection;
  // Every area this app was built with, so that a page that is switched off still marks the area it belongs to.
  const open = createMemo(() => areaOf(session.built.areas, section())?.id);
  const groups = createMemo(() => menuOf(session.areas(), open(), menuFolds()));
  createEffect(open, () => {
    if (menu) showOpen(menu);
  });
  return (
    <nav
      aria-label={text('navigation')}
      ref={(element: HTMLElement) => {
        menu = element;
      }}
    >
      {props.children}
      <For each={groups()} keyed={({ id }) => id}>
        {(group) => <Group group={group()} base={props.workspace.base()} open={open()} />}
      </For>
    </nav>
  );
}
