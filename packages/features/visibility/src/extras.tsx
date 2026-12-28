// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type ExtraListView, type ExtraRowView, getVisibilityExtras } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import type { createFilters } from './filters.tsx';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');

type Asked = ReturnType<ReturnType<typeof createFilters>['asked']>;

/** The prompts that show it: their texts, and how many more there are. */
function promptsOf(row: ExtraRowView) {
  const named = row.prompts.map((prompt) => prompt.text).join(' · ');
  const more = row.allPrompts - row.prompts.length;
  return more > 0 ? text('promptsAndMore', { prompts: named, number: numbers.format(more) }) : named;
}

function List(props: { id: string; title: string; note: string; none: string; table: string; list: ExtraListView; prices: boolean }) {
  return (
    <section class="panel" aria-labelledby={props.id}>
      <h2 id={props.id} class={styles.heading}>{props.title}</h2>
      <p class={styles.hint}>{props.note}</p>
      <Show when={props.list.latestOnly}>
        <p class={styles.hint}>{text('latestBlocks')}</p>
      </Show>
      <Show when={props.list.rows.length > 0} fallback={<p class={styles.muted}>{props.none}</p>}>
        <Show when={props.list.all > props.list.rows.length}>
          <p class={styles.hint}>{text('mostShown', { shown: numbers.format(props.list.rows.length), all: numbers.format(props.list.all) })}</p>
        </Show>
        <WideTable label={props.table}>
          <table class={styles.slots}>
            <thead>
              <tr>
                <th scope="col">{text('column.title')}</th>
                <th scope="col">{text('column.company')}</th>
                <Show when={props.prices}>
                  <th scope="col">{text('column.price')}</th>
                </Show>
                <th scope="col" class={styles.amount}>{text('column.answers')}</th>
                <th scope="col" class={styles.searches}>{text('column.prompts')}</th>
              </tr>
            </thead>
            <tbody>
              <For each={props.list.rows}>
                {(row) => (
                  <tr data-own={row.own ? 'true' : undefined}>
                    <th scope="row">
                      {row.title}
                      <Show when={row.site}>{(site) => <span class={styles.muted}> {site()}</span>}</Show>
                    </th>
                    <td>{row.company ?? text('ownerNobody')}</td>
                    <Show when={props.prices}>
                      <td>{row.price ?? '—'}</td>
                    </Show>
                    <td class={styles.amount}>{numbers.format(row.answers)}</td>
                    <td class={styles.searches}>{promptsOf(row)}</td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </WideTable>
      </Show>
    </section>
  );
}

/** What stands inside the answers beside their text and links: product cards, and blocks someone paid for. */
export function Extras(props: { project: string; asked: Asked }) {
  const found = query(() => ({
    key: ['visibility', 'extras', props.project, props.asked],
    read: (signal) => getVisibilityExtras({ path: { id: props.project }, query: props.asked, signal }),
    keepPrevious: true,
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('extrasLoading')} rows={3} /></Show>}>
        {(extras) => (
          <>
            <List id="extras-products" title={text('productsTitle')} note={text('productsNote')} none={text('noProducts')} table={text('productList')} list={extras().products} prices />
            <List id="extras-sponsored" title={text('adsTitle')} note={text('adsNote')} none={text('noAds')} table={text('adList')} list={extras().sponsored} prices={false} />
          </>
        )}
      </Show>
    </>
  );
}
