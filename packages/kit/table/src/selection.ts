// SPDX-License-Identifier: Apache-2.0
// Which rows of a table are chosen: single ones, a range of them, all that are drawn, or every row that matches the
// filters of a list the server keeps.
import { createSignal } from 'solid-js';
import type { Filter } from './model.ts';

/** What an action on many works on. The rows of other pages are known by their ids alone. */
export type Chosen =
  | { kind: 'rows'; ids: readonly string[] }
  | { kind: 'matching'; filters: readonly Filter[]; total: number };

export function createSelection(shownIds: () => readonly string[]) {
  const [picked, setPicked] = createSignal<ReadonlySet<string>>(new Set());
  const [isEverything, setEverything] = createSignal(false);
  let anchor: number | undefined;
  const has = (id: string) => isEverything() || picked().has(id);
  /** Of the rows in sight. */
  function state(): 'none' | 'some' | 'all' {
    const count = shownIds().filter(has).length;
    if (count === 0) return 'none';
    return count === shownIds().length ? 'all' : 'some';
  }
  function set(ids: Iterable<string>) {
    setEverything(false);
    setPicked(new Set(ids));
  }
  /** Picks a row, or with a range every row since the last one that was picked. */
  function pick(place: number, isTicked: boolean, isRange: boolean) {
    const from = isRange && anchor !== undefined ? Math.min(anchor, place) : place;
    const to = isRange && anchor !== undefined ? Math.max(anchor, place) : place;
    const after = new Set(isEverything() ? shownIds() : picked());
    for (const id of shownIds().slice(from, to + 1)) {
      if (isTicked) after.add(id);
      else after.delete(id);
    }
    set(after);
    anchor = place;
  }
  return {
    has,
    state,
    picked,
    isEverything,
    pick,
    pickShown: (isTicked: boolean) => set(isTicked ? shownIds() : []),
    takeEverything: () => setEverything(true),
    clear: () => set([]),
  };
}
