// SPDX-License-Identifier: Apache-2.0
/** What the destination of an entry asks before it takes one, and what its listing gives: read before sending. */
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { type DestinationSummary, getDestination } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { termLines } from './terms-labels.ts';
import styles from './terms.module.css';
import { text } from './texts/texts.ts';

type Named = Pick<DestinationSummary, 'id' | 'name'>;

/** The destination with its terms. The catalog is the same for every project. */
export const readDestination = (id: () => string) =>
  query(() => ({ key: ['submissions', 'destination', id()], read: (signal) => getDestination({ query: { id: id() }, signal }) }));

export function Terms(props: { destination: Named }) {
  const found = readDestination(() => props.destination.id);
  const lines = () => {
    const terms = found.data()?.terms;
    return terms ? termLines(terms) : [];
  };
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={lines().length > 0}>
        <div>
          <h4>{text('termsTitle', { destination: props.destination.name })}</h4>
          <dl class={styles.terms}>
            <For each={lines()}>
              {(term) => (
                <div>
                  <dt>{term.label}</dt>
                  <dd>
                    <For each={term.lines}>{(line) => <p>{line}</p>}</For>
                  </dd>
                </div>
              )}
            </For>
          </dl>
        </div>
      </Show>
    </>
  );
}
