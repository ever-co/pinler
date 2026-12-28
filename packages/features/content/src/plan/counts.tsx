// SPDX-License-Identifier: Apache-2.0
import type { ContentQueue } from '@ever-pinler/runtime-api-client/api';
import { For } from 'solid-js';
import { text } from '../texts/texts.ts';

const shown = ['suggested', 'scheduled', 'prioritized', 'written', 'declined'] as const;

/** How many headlines of the plan stand where. */
export function Counts(props: { counts: ContentQueue['counts'] }) {
  return (
    <dl class="tiles" aria-label={text('countsLabel')}>
      <For each={shown}>
        {(state) => (
          <div>
            <dt>{text(state)}</dt>
            <dd>{props.counts[state]}</dd>
          </div>
        )}
      </For>
    </dl>
  );
}
