// SPDX-License-Identifier: Apache-2.0
// Questions Pinler suggests from what the project already holds. Nothing is saved until the person saves the list.
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { type BuyerQuestionSuggestion, suggestBuyerQuestions } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import styles from './mentions.module.css';
import { Notice } from './parts.tsx';
import { basisLine, textKey } from './questions.ts';
import { text } from './texts/texts.ts';

function SuggestionRow(props: { suggestion: BuyerQuestionSuggestion; added: boolean; onAdd: () => void }) {
  return (
    <li>
      <div>
        <span>{props.suggestion.question}</span>
        <span class={styles.small}>{basisLine(props.suggestion)}</span>
      </div>
      <Show when={!props.added} fallback={<span class={styles.small}>{text('added')}</span>}>
        <button
          type="button"
          class="text-button"
          aria-label={text('addQuestion', { question: props.suggestion.question })}
          onClick={() => props.onAdd()}
        >
          {text('add')}
        </button>
      </Show>
    </li>
  );
}

export function Suggestions(props: { project: string; questions: readonly string[]; onAdd: (picked: string[]) => void }) {
  const suggest = mutation({ run: () => suggestBuyerQuestions({ path: { id: props.project }, body: {} }) });
  const list = () => suggest.answer()?.suggestions ?? [];
  const isKnown = (question: string) => props.questions.some((one) => textKey(one) === textKey(question));
  const waiting = () => list().filter((item) => !isKnown(item.question));
  return (
    <div class={styles.suggestions}>
      <div class={styles.actions}>
        <button type="button" disabled={suggest.working()} onClick={() => suggest.start()}>
          {suggest.working() ? text('suggesting') : text('suggest')}
        </button>
        <Show when={waiting().length > 1}>
          <button type="button" class="text-button" onClick={() => props.onAdd(waiting().map((item) => item.question))}>
            {text('addAll', { count: waiting().length })}
          </button>
        </Show>
      </div>
      <ErrorMessage error={suggest.error()} />
      <Notice words={suggest.answer()?.sources.keywordsProblem} />
      <Show when={suggest.succeeded() && list().length === 0 && !suggest.answer()?.sources.keywordsProblem}>
        <p class="muted">{text('nothingToSuggest')}</p>
      </Show>
      <Show when={list().length > 0}>
        <ul class={styles.boxed} aria-label={text('suggested')}>
          <For each={list()}>
            {(item) => <SuggestionRow suggestion={item} added={isKnown(item.question)} onAdd={() => props.onAdd([item.question])} />}
          </For>
        </ul>
      </Show>
    </div>
  );
}
