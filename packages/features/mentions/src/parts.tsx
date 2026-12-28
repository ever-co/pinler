// SPDX-License-Identifier: Apache-2.0
// What the panels of this section share: a notice, a field for a list, and the way through the pages of a list.
import type { JSX } from '@solidjs/web';
import { createUniqueId, For, Show } from 'solid-js';
import { pageSize } from './lines.ts';
import styles from './mentions.module.css';
import { text } from './texts/texts.ts';

/** A line about what just happened, read out when it comes. Draws nothing without words. */
export function Notice(props: { words: string | undefined }) {
  return (
    <Show when={props.words}>
      <p class="notice" role="status">
        {props.words}
      </p>
    </Show>
  );
}

/** What keeps a form from being sent. Draws nothing without a problem. */
export function Problem(props: { words: string | undefined }) {
  return (
    <Show when={props.words}>
      <p class="notice error" role="alert">
        {props.words}
      </p>
    </Show>
  );
}

interface ListFieldProps {
  label: string;
  rows: number;
  value: string;
  placeholder: string;
  /** How many lines are typed and how many may be. */
  count?: { typed: number; limit: number };
  /** Sentences read in the face of the page; addresses keep the fixed one. */
  prose?: boolean;
  ref?: (element: HTMLElement) => void;
  onValue: (value: string) => void;
}

/** A field that takes one item per line, with how many of the allowed lines are used. */
export function ListField(props: ListFieldProps) {
  const id = createUniqueId();
  const countId = `${id}-count`;
  return (
    <div class={styles.field}>
      <div class={styles.fieldHead}>
        <label for={id}>{props.label}</label>
        <Show when={props.count}>
          {(count) => (
            <span id={countId} class={styles.count}>
              {text('countOf', { count: count().typed, limit: count().limit })}
            </span>
          )}
        </Show>
      </div>
      <textarea
        id={id}
        ref={(element) => props.ref?.(element)}
        class={props.prose ? styles.prose : undefined}
        rows={props.rows}
        value={props.value}
        placeholder={props.placeholder}
        aria-describedby={props.count ? countId : undefined}
        onInput={(event) => props.onValue(event.currentTarget.value)}
      />
    </div>
  );
}

interface PagerProps {
  /** What the list holds, for a screen reader. */
  label: string;
  list: { offset: number; total: number } | undefined;
  shown: number;
  offset: number;
  /** The list is still the one of the page or the filter before. */
  waiting: boolean;
  onOffset: (offset: number) => void;
}

/**
 * The way to the page before and after. Draws nothing for a list that fits on one page. While the next list is read the
 * buttons stay and do nothing: how far they go is known only from that list, and the focus stays on the one pressed.
 */
export function Pager(props: PagerProps) {
  const hasMore = () => props.list !== undefined && props.list.offset + props.shown < props.list.total;
  function go(offset: number) {
    if (!props.waiting) props.onOffset(offset);
  }
  return (
    <Show when={props.list && (props.offset > 0 || hasMore())}>
      <nav class="pager" aria-label={props.label}>
        <button type="button" class="quiet" disabled={props.offset === 0} onClick={() => go(Math.max(0, props.offset - pageSize))}>
          {text('previous')}
        </button>
        <button type="button" class="quiet" disabled={!hasMore()} onClick={() => go(props.offset + pageSize)}>
          {text('next')}
        </button>
      </nav>
    </Show>
  );
}

/** Draws its part from the start for each new version, so a form never holds what was typed over an older one. */
export function ByVersion<Item extends { revision: number }>(props: { item: Item | undefined; children: (item: () => Item) => JSX.Element }) {
  const versions = () => (props.item ? [props.item] : []);
  return (
    <For each={versions()} keyed={(one) => one.revision}>
      {(one) => props.children(one)}
    </For>
  );
}
