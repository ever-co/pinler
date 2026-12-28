// SPDX-License-Identifier: Apache-2.0
import { For } from 'solid-js';

/** While a list is first read: grey rows where its entries will stand, and under them the words of what is read. */
export function LoadingRows(props: { label: string; rows?: number }) {
  const rows = () => Array.from({ length: props.rows ?? 3 }, (_row, place) => place);
  return (
    <div class="loading-rows" role="status">
      <For each={rows()}>
        {() => (
          <span class="loading-row" aria-hidden="true">
            <span />
            <span />
          </span>
        )}
      </For>
      <span class="loading-words">{props.label}</span>
    </div>
  );
}
