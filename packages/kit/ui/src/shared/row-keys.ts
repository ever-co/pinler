// SPDX-License-Identifier: Apache-2.0
// What single keys do in the rows of a list. A row that declares itself can be reached with "j" and "k", and the frame
// asks here what else a key does in it. A row never declares an approval: that needs its button.
export interface RowKeys {
  /** "a" */
  answer?: () => void;
  /** "e" */
  close?: () => void;
  /** "s" */
  putOff?: () => void;
}

const declared = new WeakMap<Element, () => RowKeys>();

/** For the `ref` of a row. The row takes the focus itself, so Enter cannot press a button by accident. */
export function declareRow(row: HTMLElement, keys: () => RowKeys) {
  declared.set(row, keys);
  row.dataset.keyRow = '';
  row.tabIndex = -1;
}

/** The rows inside a part of the page, in their order. */
export function rowsIn(part: ParentNode): HTMLElement[] {
  return [...part.querySelectorAll<HTMLElement>('[data-key-row]')].filter((row) => declared.has(row));
}

export function keysOfRow(row: Element): RowKeys {
  return declared.get(row)?.() ?? {};
}
