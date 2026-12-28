// SPDX-License-Identifier: Apache-2.0
import * as Parts from '@kobalte/core/dropdown-menu';
import type { JSX } from '@solidjs/web';
import { createSignal, For, Show } from 'solid-js';
import { Icon, type IconName } from '../icon.tsx';
import { Link } from '../shared/links.tsx';
import styles from './primitives.module.css';

interface Entry {
  id: string;
  label: string;
  icon?: IconName;
}

export interface MenuEntry extends Entry {
  disabled?: boolean;
  /** It opens a dialog, which gives the focus back to where it was. So it runs when the button has the focus again. */
  opensDialog?: boolean;
  onSelect: () => void;
}

/** An entry that leads to a page. It is a link, so it opens in a new tab as every link does. */
export interface MenuLink extends Entry {
  href: string;
}

export interface MenuProps {
  /** What the button says. With a `trigger`, its name for screen readers and its tooltip. */
  label: string;
  entries: readonly (MenuEntry | MenuLink)[];
  /** What the button shows instead of its label, such as one icon. */
  trigger?: JSX.Element;
  triggerClass?: string;
  /** -1 in a list with keys of its own, where Tab stops at the row a person holds and passes over the others. */
  triggerTabIndex?: 0 | -1;
  placement?: 'bottom-start' | 'bottom-end';
}

const isLink = (entry: MenuEntry | MenuLink): entry is MenuLink => 'href' in entry;

function Words(props: { entry: Entry }) {
  return (
    <>
      <Show when={props.entry.icon}>{(name) => <Icon name={name()} />}</Show>
      <Parts.ItemLabel>{props.entry.label}</Parts.ItemLabel>
    </>
  );
}

/** The menu closes with the click of the link and not before it: a link that is gone leads nowhere. */
function LinkItem(props: { entry: MenuLink; onOpen: () => void }) {
  return (
    <Parts.Item
      as={Link}
      href={props.entry.href}
      class={styles.entry}
      closeOnSelect={false}
      onClick={props.onOpen}
      onKeyDown={(event: KeyboardEvent & { currentTarget: HTMLElement }) => {
        // Enter opens a link by itself, and in a menu the space bar does the same.
        if (event.key !== ' ') return;
        event.preventDefault();
        event.currentTarget.click();
      }}
    >
      <Words entry={props.entry} />
    </Parts.Item>
  );
}

/** A button that opens a short list of actions or pages. The page behind it stays usable and does not move. */
export function Menu(props: MenuProps) {
  let opener: HTMLElement | undefined;
  let leftForAnotherPlace = false;
  let openDialog: (() => void) | undefined;
  const [open, setOpen] = createSignal(false);

  // The library gives the focus back only for menus that block the page.
  function change(next: boolean) {
    setOpen(next);
    const closedFromInside = !next && !leftForAnotherPlace;
    leftForAnotherPlace = false;
    if (!closedFromInside) return;
    const afterwards = openDialog;
    openDialog = undefined;
    requestAnimationFrame(() => {
      opener?.focus({ preventScroll: true });
      afterwards?.();
    });
  }
  function select(entry: MenuEntry) {
    if (entry.opensDialog) openDialog = entry.onSelect;
    else entry.onSelect();
  }
  return (
    <Parts.Root modal={false} placement={props.placement ?? 'bottom-start'} gutter={4} open={open()} onOpenChange={change}>
      <Parts.Trigger
        ref={(element: HTMLElement) => {
          opener = element;
        }}
        class={props.triggerClass}
        tabindex={props.triggerTabIndex}
        aria-label={props.trigger ? props.label : undefined}
        title={props.trigger ? props.label : undefined}
      >
        <Show
          when={props.trigger}
          fallback={
            <>
              {props.label}
              <Icon name="chevron-right" class={styles.chevron} />
            </>
          }
        >
          {props.trigger}
        </Show>
      </Parts.Trigger>
      <Parts.Portal>
        <Parts.Content
          class={[styles.layer, styles.menu]}
          onInteractOutside={() => {
            leftForAnotherPlace = true;
          }}
        >
          <For each={props.entries}>
            {(entry) =>
              isLink(entry) ? (
                <LinkItem entry={entry} onOpen={() => change(false)} />
              ) : (
                <Parts.Item class={styles.entry} disabled={entry.disabled} onSelect={() => select(entry)}>
                  <Words entry={entry} />
                </Parts.Item>
              )
            }
          </For>
        </Parts.Content>
      </Parts.Portal>
    </Parts.Root>
  );
}
