// SPDX-License-Identifier: Apache-2.0
// What one step of a list is made of. The list of a path, a plan and the plan a person changes share it.
import { For, Show } from 'solid-js';
import { Icon, type IconName } from '../icon.tsx';
import styles from './steps.module.css';

/** Where a step of a path stands: it is done, it is the one in hand, or it comes later or cannot begin yet. */
export type StepState = 'done' | 'now' | 'not_yet' | 'blocked';

/** Where a step of a plan stands. A plan that nobody started has none. */
export type PlanState = 'done' | 'working' | 'waits' | 'not_started' | 'left_out' | 'failed';

export type AnyState = StepState | PlanState;

/** The step a person looks for: the one in hand, or the one that waits for them. */
const inHand: readonly AnyState[] = ['now', 'working', 'waits'];
export const isInHand = (state: AnyState | undefined) => state !== undefined && inHand.includes(state);

/** The number of a step, or the sign that it is done or failed. The state stands beside it in words. */
export function StepMark(props: { place: number; state?: AnyState }) {
  const sign = (): IconName | undefined => {
    if (props.state === 'done') return 'check';
    if (props.state === 'failed') return 'x';
    return undefined;
  };
  return (
    <span class={styles.mark} aria-hidden="true">
      <Show when={sign()} fallback={props.place}>
        {(name) => <Icon name={name()} />}
      </Show>
    </span>
  );
}

/** The second line of a step: its state, and what else there is to say in a few words. */
export function StepLine(props: { word?: string; words: readonly (string | undefined)[] }) {
  const rest = () => props.words.filter(Boolean).join(' · ');
  return (
    <Show when={props.word || rest()}>
      <p class={styles.line}>
        <Show when={props.word}>
          <span class={styles.state}>{props.word}</span>
        </Show>
        <Show when={props.word && rest()}> · </Show>
        {rest()}
      </p>
    </Show>
  );
}

/** One thing a person reads about a step before they say yes, such as what it changes. */
export interface StepFact {
  name: string;
  words: string;
}

export function StepFacts(props: { facts: readonly StepFact[] }) {
  return (
    <Show when={props.facts.length > 0}>
      <dl class={styles.facts}>
        <For each={props.facts} keyed={(fact) => fact.name}>
          {(fact) => (
            <div>
              <dt>{fact().name}</dt>
              <dd>{fact().words}</dd>
            </div>
          )}
        </For>
      </dl>
    </Show>
  );
}
