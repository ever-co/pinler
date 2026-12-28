// SPDX-License-Identifier: Apache-2.0
import * as Parts from '@kobalte/core/dropdown-menu';
import type { JSX } from '@solidjs/web';
import { createUniqueId, For, Show, useContext } from 'solid-js';
import { Icon } from '../icon.tsx';
import { LayerPlace } from './layer-place.ts';
import styles from './link-menu.module.css';

export interface LinkMenuEntry {
  id: string;
  label: string;
  /** One short line under the label. */
  line?: string;
  /** A picture on a white tile before the label. */
  picture?: string;
  /** Where the entry leads, in this tab. Absent for the place the person is in: it is marked and leads nowhere. */
  href?: string;
  /** A longer name for screen readers and the tooltip. */
  title?: string;
}

export interface LinkMenuProps {
  /** The name of the button that opens it. */
  label: string;
  /** What the button shows. */
  trigger: JSX.Element;
  triggerClass?: string;
  title: string;
  entries: readonly LinkMenuEntry[];
  /** Entries under a hairline, after the others. */
  more?: readonly LinkMenuEntry[];
  /** Said beside the entry of the place the person is in. */
  here: string;
  placement?: 'bottom-start' | 'bottom-end' | 'right-start';
}

function Entry(props: { entry: LinkMenuEntry; here: string }) {
  const body = () => (
    <>
      <Show when={props.entry.picture} fallback={<span class={styles.tile}>{<Icon name="circle-plus" />}</span>}>
        {(picture) => (
          <span class={styles.tile}>
            <img src={picture()} alt="" width="24" height="24" />
          </span>
        )}
      </Show>
      <span class={styles.text}>
        <span class={styles.name}>{props.entry.label}</span>
        <Show when={props.entry.line}>{(line) => <span class={styles.line}>{line()}</span>}</Show>
      </span>
    </>
  );
  return (
    <Show
      when={props.entry.href}
      fallback={
        <Parts.Item class={styles.entry} aria-current="page" disabled>
          {body()}
          <span class={styles.here} title={props.here}>
            <Icon name="check" />
            <span class={styles.hidden}>{props.here}</span>
          </span>
        </Parts.Item>
      }
    >
      {(href) => (
        <Parts.Item
          as="a"
          href={href()}
          class={styles.entry}
          title={props.entry.title}
          aria-label={props.entry.title}
          onSelect={() => window.location.assign(href())}
        >
          {body()}
        </Parts.Item>
      )}
    </Show>
  );
}

/** A button that opens a list of places to go, each a plain link in this tab, as the App Launcher of the Ever apps. */
export function LinkMenu(props: LinkMenuProps) {
  const titleId = createUniqueId();
  let opener: HTMLElement | undefined;
  const place = useContext(LayerPlace);
  let leftForAnotherPlace = false;

  // The library gives the focus back only for menus that block the page, and this one leaves the page usable.
  function returnFocus(open: boolean) {
    const closedFromInside = !open && !leftForAnotherPlace;
    leftForAnotherPlace = false;
    if (closedFromInside) requestAnimationFrame(() => opener?.focus({ preventScroll: true }));
  }
  return (
    <Parts.Root modal={false} placement={props.placement ?? 'bottom-start'} gutter={4} onOpenChange={returnFocus}>
      <Parts.Trigger
        ref={(element: HTMLElement) => {
          opener = element;
        }}
        class={props.triggerClass}
        aria-label={props.label}
        title={props.label}
      >
        {props.trigger}
      </Parts.Trigger>
      <Parts.Portal mount={place()}>
        <Parts.Content
          class={styles.menu}
          aria-labelledby={titleId}
          onInteractOutside={() => {
            leftForAnotherPlace = true;
          }}
        >
          <p class={styles.title} id={titleId}>
            {props.title}
          </p>
          <For each={props.entries}>{(entry) => <Entry entry={entry} here={props.here} />}</For>
          <Show when={props.more?.length}>
            <Parts.Separator class={styles.separator} />
            <For each={props.more}>{(entry) => <Entry entry={entry} here={props.here} />}</For>
          </Show>
        </Parts.Content>
      </Parts.Portal>
    </Parts.Root>
  );
}
