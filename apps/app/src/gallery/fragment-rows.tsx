// SPDX-License-Identifier: Apache-2.0
import { useFragmentTarget } from '@ever-pinler/kit-ui';
import { createSignal, For, onSettled, Show } from 'solid-js';
import { KitGroups } from './groups.tsx';

const firstRows = Array.from({ length: 30 }, (_, index) => index + 1);
// Later than the browser's own jump to `#row-…`, which therefore finds nothing.
const arrival = 600;

/** A list that arrives after the page, so the place named after `#` exists only later. */
export default function FragmentRowsGroup() {
  const [rows, setRows] = createSignal<number[]>([]);
  onSettled(() => {
    const timer = setTimeout(() => setRows(firstRows), arrival);
    return () => clearTimeout(timer);
  });
  // Each redraw hands in a new list, so the helper runs again and must still leave the page where it is.
  const arrived = () => {
    const list = rows();
    if (list.length === 0) return undefined;
    return list;
  };
  useFragmentTarget('row-', arrived);
  const addRow = () => setRows((current) => [...current, current.length + 1]);
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <div>
          <h1>Rows</h1>
          <p>The rows arrive after the page. The row named in the address takes the focus once.</p>
        </div>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/fragment" />
        <section class="panel stack" aria-labelledby="rows-heading">
          <h2 id="rows-heading" class="panel-title">
            Observations
          </h2>
          <div class="actions">
            <button type="button" onClick={addRow}>
              Add a row
            </button>
          </div>
          <Show when={rows().length > 0} fallback={<p class="muted">Loading rows...</p>}>
            <ul class="stack">
              <For each={rows()}>
                {(row) => (
                  <li id={`row-${row}`} tabindex="-1">
                    Row {row}
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </section>
      </div>
    </main>
  );
}
