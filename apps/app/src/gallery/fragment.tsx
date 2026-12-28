// SPDX-License-Identifier: Apache-2.0
import { Link } from '@ever-pinler/kit-ui';
import { For } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

const targets = [7, 24];

/** Links to a place inside another page, followed inside the app without loading it again. */
export default function FragmentGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <div>
          <h1>Places inside a page</h1>
          <p>A link names a row after #. The row takes the focus when its list arrives, then the page stays put.</p>
        </div>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/fragment" />
        <Specimen name="Links to a row" classes="text-link">
          <ul class="stack">
            <For each={targets}>
              {(row) => (
                <li>
                  <Link class="text-link" href={`/kit/fragment/rows#row-${row}`}>
                    Open row {row}
                  </Link>
                </li>
              )}
            </For>
          </ul>
        </Specimen>
      </div>
    </main>
  );
}
