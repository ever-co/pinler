// SPDX-License-Identifier: Apache-2.0
import { createEffect, For, Show } from 'solid-js';
import { Menu } from '../primitives/menu.tsx';
import { Link } from './links.tsx';
import styles from './section-pages.module.css';

export interface SectionPage {
  href: string;
  label: string;
}

export interface SectionPagesProps {
  /** What the row is called for screen readers. */
  label: string;
  pages: readonly SectionPage[];
  /** The address of the page that is open. Absent on a page the row does not name. */
  open?: string;
  /** Pages people need less often, in a menu at the end of the row. The open one stands in the row. */
  more?: { label: string; pages: readonly SectionPage[] };
}

/** Moves a row that is wider than the screen so that the open page stands in the middle of it. */
function showOpen(row: HTMLElement) {
  const open = row.querySelector('[aria-current="page"]');
  if (!open || row.scrollWidth <= row.clientWidth) return;
  const link = open.getBoundingClientRect();
  const frame = row.getBoundingClientRect();
  row.scrollLeft += link.left + link.width / 2 - (frame.left + frame.width / 2);
}

/** The pages of one section, as a row of links under the title of the page; the open one is underlined in the ink. */
export function SectionPages(props: SectionPagesProps) {
  let row: HTMLElement | undefined;
  const isOpen = (page: SectionPage) => page.href === props.open;
  const inRow = () => [...props.pages, ...(props.more?.pages.filter(isOpen) ?? [])];
  const inMenu = () => (props.more?.pages ?? []).filter((page) => !isOpen(page));
  createEffect(
    () => props.open,
    () => {
      if (row) showOpen(row);
    },
  );
  return (
    <nav
      class={styles.row}
      aria-label={props.label}
      ref={(element: HTMLElement) => {
        row = element;
      }}
    >
      <For each={inRow()} keyed={(page) => page.href}>
        {(page) => (
          <Link class={styles.page} href={page().href} aria-current={isOpen(page()) ? 'page' : undefined}>
            {page().label}
          </Link>
        )}
      </For>
      <Show when={inMenu().length > 0}>
        <Menu
          label={props.more?.label ?? ''}
          triggerClass={styles.more}
          entries={inMenu().map(({ href, label }) => ({ id: href, href, label }))}
        />
      </Show>
    </nav>
  );
}
