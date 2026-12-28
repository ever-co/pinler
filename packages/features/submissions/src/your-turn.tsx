// SPDX-License-Identifier: Apache-2.0
import { Link } from '@ever-pinler/kit-ui';
import { For, Show } from 'solid-js';
import { formAddressOf, monogramOf, yourTurn } from './labels.ts';
import { EntryState, entryAddress, OutLink, readEntries } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

/**
 * The entries a person finishes: approved entries of a web form, which Pinler never sends, and entries waiting on an
 * answer of the person. Each opens its form beside the app or its entry page.
 */
export function YourTurn(props: { project: string; base: string }) {
  const list = readEntries(() => props.project);
  const waiting = () => yourTurn(list.data() ?? []);
  return (
    <Show when={waiting().length > 0}>
      <section class="panel" aria-label={text('yourTurn')}>
        <div class="panel-title">
          <h2>{text('yourTurn')}</h2>
          <span class="counter">{text('entries', { count: waiting().length })}</span>
        </div>
        <p class={styles.muted}>{text('yourTurnNote')}</p>
        <ul class={styles.items}>
          <For each={waiting()}>
            {(item) => (
              <li class={styles.item}>
                <span class={styles.mark} aria-hidden="true">
                  {monogramOf(item.destination?.name ?? item.destinationId)}
                </span>
                <div class={styles.itemBody}>
                  <h3>{item.destination?.name ?? item.destinationId}</h3>
                  <p class={styles.line}>
                    <EntryState state={item.state} />
                  </p>
                </div>
                <div class={styles.itemControls}>
                  <Show when={formAddressOf(item)}>{(url) => <OutLink href={url()}>{text('openForm')}</OutLink>}</Show>
                  <Link href={entryAddress(props.base, item.id)}>{text('review')}</Link>
                </div>
              </li>
            )}
          </For>
        </ul>
      </section>
    </Show>
  );
}
