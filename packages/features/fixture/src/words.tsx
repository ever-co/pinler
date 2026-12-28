// SPDX-License-Identifier: Apache-2.0
import { Empty, ErrorMessage } from '@ever-pinler/kit-ui';
import { addWord, listWords } from '@ever-pinler/runtime-api-client/example';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import styles from './words.module.css';

const wordsKey = ['words'];

export default function Words() {
  const cache = useCache();
  const words = query(() => ({ key: wordsKey, read: (signal) => listWords({ signal }) }));
  const add = mutation({
    run: (text: string) => addWord({ body: { text } }),
    onDone: () => cache.invalidate(wordsKey),
  });

  async function addFrom(form: HTMLFormElement) {
    const text = String(new FormData(form).get('text'));
    const added = await add.run(text).catch(() => undefined);
    if (added) form.reset();
  }
  return (
    <section class={`panel form-panel ${styles.words}`} aria-label="Words">
      <h2>Words</h2>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void addFrom(event.currentTarget);
        }}
      >
        <label>
          New word
          <input name="text" required maxlength={80} autocomplete="off" />
        </label>
        <ErrorMessage error={add.error()} />
        <button type="submit" class="primary" disabled={add.working()}>
          Add word
        </button>
      </form>
      <ErrorMessage error={words.error()} />
      <Show when={words.pending()}>
        <p role="status">Loading words…</p>
      </Show>
      <Show when={words.data()}>
        {(list) => (
          <Show when={list().length > 0} fallback={<Empty title="No words yet" />}>
            <ul>
              <For each={list()}>{(word) => <li>{word.text}</li>}</For>
            </ul>
          </Show>
        )}
      </Show>
    </section>
  );
}
