// SPDX-License-Identifier: Apache-2.0
// Asking a connected model for the article of a headline. What one attempt uses stands beside the button that starts it.
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { priceContentArticle, writeContentArticle } from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { Show } from 'solid-js';
import styles from '../content.module.css';
import { keys } from '../keys.ts';
import { requestKeys } from '../lib/request-keys.ts';
import { beforeStartLine, monthIsFull } from '../lib/writing.ts';
import { usePlanRefresh } from '../refresh.ts';
import { text } from '../texts/texts.ts';
import { ConnectWriter, WriterPicker, writerChoice } from './writers.tsx';

interface WriteProps {
  project: string;
  base: string;
  headline: string;
  onStarted: () => void;
}

function WriteForm(props: WriteProps & { writers: ReturnType<typeof writerChoice>; writer: { id: string; name: string } }) {
  const refresh = usePlanRefresh(() => props.project);
  const path = () => ({ id: props.project, headlineId: props.headline });
  const clicks = requestKeys();
  const price = query(() => {
    const [at, writerId] = [path(), props.writer.id];
    return {
      key: keys.writingPrice(props.project, props.headline, writerId),
      // The settings and the prices of the model may have changed since it was read the last time.
      freshFor: 0,
      read: (signal) => priceContentArticle({ path: at, query: { writerId }, signal }),
    };
  });
  const write = mutation({
    run: (writerId: string) => writeContentArticle({ path: path(), body: { writerId }, requestKey: clicks.of(writerId) }),
    onDone: (_job, writerId) => {
      clicks.confirm(writerId);
      props.onStarted();
      return refresh();
    },
  });
  const mayStart = () => {
    const found = price.data();
    return found !== undefined && !monthIsFull(found.month);
  };
  return (
    <div class={styles.ask}>
      <p class={styles.intro}>{text('writeIntro', { name: props.writer.name })}</p>
      <WriterPicker writers={props.writers} disabled={write.working()} />
      <p class={styles.price} role="status">
        <Show when={price.data()} fallback={price.loading() ? text('readingPrice') : undefined}>
          {(found) => beforeStartLine(found())}
        </Show>
      </p>
      <ErrorMessage error={write.error() ?? price.error()} />
      <div class={styles.actions}>
        <button type="button" disabled={write.working() || !mayStart()} onClick={() => write.start(props.writer.id)}>
          {write.working() ? text('asking') : text('writeWith', { name: props.writer.name })}
        </button>
      </div>
    </div>
  );
}

/** Draws nothing until the models are known. Without a connected one it says where to connect it. */
export function WriteArticle(props: WriteProps) {
  const writers = writerChoice();
  return (
    <Show when={!writers.pending()}>
      <Show
        when={writers.chosen()}
        fallback={
          <ConnectWriter base={props.base} before={text('canAlsoWrite')} after={` ${text('withYourKey')}`} error={writers.error()} />
        }
      >
        {(writer) => <WriteForm {...props} writers={writers} writer={writer()} />}
      </Show>
    </Show>
  );
}
