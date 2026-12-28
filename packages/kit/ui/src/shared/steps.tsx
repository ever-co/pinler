// SPDX-License-Identifier: Apache-2.0
// Steps in their order. Each says in words where it stands, so nobody has to read a colour or a place on a line.
import type { JSX } from '@solidjs/web';
import { For, Show } from 'solid-js';
import { text } from '../texts/texts.ts';
import { isInHand, StepLine, StepMark, type StepState } from './step-parts.tsx';
import styles from './steps.module.css';

export interface Step {
  /** What the person does, as a short order: "Read your site". */
  name: string;
  state: StepState;
  /** What came of a step that is done, what one needs, or why it cannot begin. */
  line?: string;
  /** The one button of the step, and with it what puts the step away. */
  action?: JSX.Element;
}

const stateWords = { done: 'stepDone', now: 'stepNow', not_yet: 'stepNotYet', blocked: 'stepBlocked' } as const;

/** The steps of one path, such as those of a campaign, or what a new project does next. */
export function StepList(props: { label: string; steps: readonly Step[] }) {
  return (
    <div class={styles.room}>
      <ol class={styles.list} aria-label={props.label}>
        <For each={props.steps} keyed={false}>
          {(step, place) => (
            <li class={styles.step} data-step={step().state} aria-current={isInHand(step().state) ? 'step' : undefined}>
              <StepMark place={place + 1} state={step().state} />
              <div class={styles.words}>
                <p class={styles.name}>{step().name}</p>
                <StepLine word={text(stateWords[step().state])} words={[step().line]} />
              </div>
              <Show when={step().action}>
                <div class={styles.actions}>{step().action}</div>
              </Show>
            </li>
          )}
        </For>
      </ol>
    </div>
  );
}
