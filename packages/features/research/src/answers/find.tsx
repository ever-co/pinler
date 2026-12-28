// SPDX-License-Identifier: Apache-2.0
import type { OwnAnswerProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Field, Link } from '@ever-pinler/kit-ui';
import { listRuns, type Run } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import styles from '../research.module.css';
import { text } from '../texts/texts.ts';
import { matchesOf } from './matches.ts';
import { mostNamed } from './read.tsx';

const longestWords = 160;

/** Searches the findings of the newest runs for words a person types. */
export default function FindAnswer(props: OwnAnswerProps) {
  const [words, setWords] = createSignal('');
  const search = mutation<string, readonly Run[]>({
    run: () => listRuns({ path: { id: props.project.id }, query: { limit: mostNamed } }),
  });
  const matches = () => matchesOf(search.answer() ?? [], search.input() ?? '', mostNamed);
  function summary({ length: count }: readonly Run[]): string {
    if (count === 0) return text('noRunsYet');
    return text(matches().length > 0 ? 'matchingEvidence' : 'noMatchingEvidence', { count });
  }
  return (
    <>
      <form
        class={styles.question}
        onSubmit={(event) => {
          event.preventDefault();
          if (words().trim()) search.start(words());
        }}
      >
        <Field label={text('findText')}>
          {(control) => (
            <input
              id={control.id}
              type="search"
              required
              maxlength={longestWords}
              aria-describedby={control.describedBy}
              value={words()}
              onInput={(event) => setWords(event.currentTarget.value)}
            />
          )}
        </Field>
        <button type="submit" disabled={search.working() || !words().trim()}>
          {search.working() ? text('readingResearch') : text('findEvidence')}
        </button>
      </form>
      <ErrorMessage error={search.error()} />
      <Show when={search.answer()}>
        {(runs) => (
          <>
            <p role="status">{summary(runs())}</p>
            <Show
              when={matches().length > 0}
              fallback={
                <Link class="text-link" href={`${props.base}/runs`} onClick={() => props.onFollow()}>
                  {text('viewResearchHistory')}
                </Link>
              }
            >
              <ul>
                <For each={matches()} keyed={(match) => match.id}>
                  {(match) => (
                    <li>
                      <Link class="row-title" href={`${props.base}${match().path}`} onClick={() => props.onFollow()}>
                        {match().label}
                      </Link>
                      <small>{match().value}</small>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
          </>
        )}
      </Show>
    </>
  );
}
