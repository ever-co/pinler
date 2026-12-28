// SPDX-License-Identifier: Apache-2.0
/** The questions Pinler answers itself: the list to pick one from, and a question with its answer in the conversation. */
import { labelOf, type OwnQuestion, type Placed, type SidePanelProps } from '@ever-pinler/contract-feature';
import { Part, screenOf, useFrame } from '@ever-pinler/contract-feature/view';
import { createUniqueId, For, Show, untrack } from 'solid-js';
import styles from './chat.module.css';
import type { OwnTurn } from './own.ts';
import { text } from './texts/texts.ts';

export const wordsOf = ({ feature, entry }: Placed<OwnQuestion>) => labelOf(feature, entry.label);

/** The list a conversation begins with. It is there with a model and without one. */
export function OwnQuestions(props: { questions: readonly Placed<OwnQuestion>[]; onAsk: (question: Placed<OwnQuestion>) => void }) {
  const titleId = createUniqueId();
  return (
    <Show when={props.questions.length > 0}>
      <section class={styles.ownGroup} aria-labelledby={titleId}>
        <h4 id={titleId} class={styles.ownTitle}>
          {text('ownQuestions')}
        </h4>
        <p class={styles.note}>{text('ownQuestionsNote')}</p>
        <ul class={styles.ownQuestions}>
          <For each={props.questions}>
            {(question) => (
              <li>
                <button type="button" class={styles.ownQuestion} onClick={() => props.onAsk(question)}>
                  {wordsOf(question)}
                </button>
              </li>
            )}
          </For>
        </ul>
      </section>
    </Show>
  );
}

/** A question with the answer its feature draws. The answer stays as it is while the conversation goes on. */
export function OwnTurnItem(props: { turn: OwnTurn; project: SidePanelProps['project']; onFollow: () => void }) {
  const frame = useFrame();
  const { feature, entry } = untrack(() => props.turn.question);
  const Answer = screenOf(feature, entry.view);
  return (
    <>
      <li id={props.turn.id} class={styles.message} data-author="person" tabindex="-1">
        <span class={styles.author}>{text('you')}</span>
        <p class={styles.paragraph}>{props.turn.words}</p>
      </li>
      <li class={[styles.message, styles.ownReply]} data-author="assistant">
        <span class={styles.author}>{text('pinler')}</span>
        <div class={styles.ownAnswer}>
          <Part>
            <Answer project={props.project} base={frame.base()} request={props.turn.request} onFollow={() => props.onFollow()} />
          </Part>
        </div>
      </li>
    </>
  );
}
