// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type FoundCompanyView, listVisibilityFoundCompanies } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
/** More than these are slips and one-off mentions. */
const shown = 10;

/** What stands in the place of the list until it came, or when it did not. Without a company there is no list. */
function Waiting(props: { error: unknown; loading: boolean }) {
  return (
    <Show when={props.error} fallback={<Show when={props.loading}><LoadingRows label={text('foundLoading')} rows={2} /></Show>}>
      {(error) => <ErrorMessage error={error()} />}
    </Show>
  );
}

/** The companies the answers of the last weeks name beside the tracked ones, each with the way to track it. */
export function FoundCompanies(props: { project: string; onTrack: (company: FoundCompanyView) => void }) {
  const list = query(() => ({
    key: ['visibility', 'companies-found', props.project],
    read: (signal) => listVisibilityFoundCompanies({ path: { id: props.project }, query: {}, signal }),
  }));
  const companies = () => list.data()?.companies.slice(0, shown) ?? [];
  return (
    <Show when={companies().length > 0} fallback={<Waiting error={list.error()} loading={!list.data()} />}>
      <div>
        <h3 class={styles.subheading}>{text('foundTitle')}</h3>
        <p class={styles.hint}>{text('foundNote', { number: numbers.format(list.data()?.read ?? 0) })}</p>
        <WideTable label={text('foundList')}>
          <table class={styles.slots}>
            <thead>
              <tr>
                <th scope="col">{text('column.company')}</th>
                <th scope="col">{text('column.answers')}</th>
                <th scope="col">{text('column.prompts')}</th>
                <th scope="col">
                  <span class={styles.offscreen}>{text('column.actions')}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              <For each={companies()}>
                {(one) => (
                  <tr>
                    <th scope="row">
                      {one.name}
                      <span class={styles.routeDetail}>{one.site}</span>
                    </th>
                    <td>{numbers.format(one.answers)}</td>
                    <td>{numbers.format(one.prompts)}</td>
                    <td>
                      <div class={styles.rowButtons}>
                        <button type="button" class="quiet" aria-label={text('trackCompany', { name: one.name })} onClick={() => props.onTrack(one)}>
                          {text('track')}
                        </button>
                      </div>
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </WideTable>
      </div>
    </Show>
  );
}
