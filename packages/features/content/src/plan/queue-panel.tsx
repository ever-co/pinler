// SPDX-License-Identifier: Apache-2.0
// The headlines that wait for their article, in the order they are written.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import type { ContentQueue } from '@ever-pinler/runtime-api-client/api';
import type { Query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import styles from '../content.module.css';
import { paceLabel } from '../lib/settings.ts';
import { text } from '../texts/texts.ts';
import { AddHeadlines } from './add-headlines.tsx';
import { QueueItem } from './queue-item.tsx';

interface QueueProps {
  project: string;
  base: string;
  queue: Query<ContentQueue>;
  onArticle: (article: string) => void;
}

export function Queue(props: QueueProps) {
  // One headline is edited at a time.
  const [editing, setEditing] = createSignal<string>();
  const items = () => props.queue.data()?.items;
  return (
    <section class="panel" aria-labelledby="content-queue-title">
      <div class="panel-title">
        <h2 id="content-queue-title">{text('queueTitle')}</h2>
        <Show when={props.queue.data()}>
          {(plan) => <span class="counter">{paceLabel(plan().pace.count, plan().pace.period)}</span>}
        </Show>
      </div>
      <ErrorMessage error={props.queue.error()} />
      <Show when={props.queue.loading()}>
        <LoadingRows label={text('loadingQueue')} rows={4} />
      </Show>
      <ForEditors>
        <AddHeadlines project={props.project} />
      </ForEditors>
      <Show when={items()?.length === 0}>
        <Empty title={text('queueEmpty')}>
          <ForEditors first>
            <p>{text('queueEmptyNote')}</p>
          </ForEditors>
        </Empty>
      </Show>
      <Show when={items()?.length}>
        <ol class={styles.entries}>
          <For each={items() ?? []} keyed={(item) => item.id}>
            {(item) => (
              <QueueItem
                project={props.project}
                base={props.base}
                item={item()}
                editing={editing() === item().id}
                onEdit={(open) => setEditing(open ? item().id : undefined)}
                onArticle={props.onArticle}
              />
            )}
          </For>
        </ol>
      </Show>
    </section>
  );
}
