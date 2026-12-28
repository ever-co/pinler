// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { getVisibilitySourceStability, type PromptStabilityView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import type { createFilters } from './filters.tsx';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en', { maximumFractionDigits: 0 });
const first = 10;

type Asked = ReturnType<ReturnType<typeof createFilters>['asked']>;

function Row(props: { row: PromptStabilityView }) {
  return (
    <tr>
      <th scope="row">{props.row.prompt}</th>
      <td class={styles.amount}>{numbers.format(props.row.stability)}</td>
      <td class={styles.searches}>{props.row.few ? text('settledFew', { count: props.row.compared, number: numbers.format(props.row.compared) }) : text(`settled.${props.row.label}`)}</td>
    </tr>
  );
}

/** How many of the sources of each prompt stay from one day to the next: the least settled first, those with too few days last. */
export function SettledSources(props: { project: string; asked: Asked }) {
  const [all, setAll] = createSignal(false);
  const found = query(() => ({
    key: ['visibility', 'source-stability', props.project, props.asked],
    read: (signal) => getVisibilitySourceStability({ path: { id: props.project }, query: props.asked, signal }),
    keepPrevious: true,
  }));
  return (
    <section class="panel" aria-labelledby="visibility-settled">
      <h2 id="visibility-settled" class={styles.heading}>{text('settledTitle')}</h2>
      <p class={styles.hint}>{text('settledNote')}</p>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('settledLoading')} rows={3} /></Show>}>
        {(view) => (
          <Show when={view().prompts.length > 0} fallback={<p class={styles.muted}>{text('settledNone')}</p>}>
            <WideTable label={text('settledList')}>
              <table class={styles.slots}>
                <thead>
                  <tr>
                    <th scope="col">{text('column.prompt')}</th>
                    <th scope="col" class={styles.amount}>{text('column.settled')}</th>
                    <th scope="col" class={styles.searches}>{text('column.meaning')}</th>
                  </tr>
                </thead>
                <tbody>
                  <For each={all() ? view().prompts : view().prompts.slice(0, first)}>{(row) => <Row row={row} />}</For>
                </tbody>
              </table>
            </WideTable>
            <Show when={!all() && view().prompts.length > first}>
              <button type="button" class={['quiet', styles.more]} onClick={() => setAll(true)}>
                {text('settledMore', { number: numbers.format(view().prompts.length) })}
              </button>
            </Show>
            <Show when={all() && view().all > view().prompts.length}>
              <p class={styles.hint}>{text('settledShown', { shown: numbers.format(view().prompts.length), all: numbers.format(view().all) })}</p>
            </Show>
          </Show>
        )}
      </Show>
    </section>
  );
}
