// SPDX-License-Identifier: Apache-2.0
// A plan in the order it is worked through. A person reads it before they say yes, so each step says what it changes,
// how that is taken back, what it costs and what leaves Pinler.
import type { JSX } from '@solidjs/web';
import { createEffect, createSignal, For, Show } from 'solid-js';
import { text } from '../texts/texts.ts';
import { isInHand, type PlanState, type StepFact, StepFacts, StepLine, StepMark } from './step-parts.tsx';
import styles from './steps.module.css';

/**
 * What is different in Pinler after a step. One that only looks changes nothing, and what a person does themselves is
 * theirs. Everything else says how it is taken back, or why that is not possible.
 */
export type PlanChange = 'nothing' | 'yours' | { what: string; undo: string };

export interface PlanStep {
  id: string;
  /** What is done, as a short order: "Write a draft for each, up to 12". */
  name: string;
  /** The part of Pinler that does it. */
  part: string;
  change: PlanChange;
  /** What a service outside gets to see, and which one it is. Nothing for a step that stays in Pinler. */
  leaves?: string;
  state?: PlanState;
  /** What it costs at most, or what it did cost, with the currency. Nothing for a step without a price. */
  cost?: string;
  /** Why the step cannot be done as it stands: "Step 3 needs what step 2 finds." */
  problem?: string;
  /** What to do with the step itself, such as taking back what it made. */
  action?: JSX.Element;
}

const stateWords = {
  done: 'stepDone',
  working: 'stepWorking',
  waits: 'stepWaits',
  not_started: 'stepNotStarted',
  left_out: 'stepLeftOut',
  failed: 'stepFailed',
} as const satisfies Record<PlanState, string>;
export const stateWord = (state: PlanState | undefined) => state && text(stateWords[state]);

/** The words beside the part. What a step changes has a line of its own, so only "nothing" stands here. */
export const lineOf = (step: PlanStep) => [step.part, step.change === 'nothing' ? text('planChangesNothing') : undefined];

export function factsOf(step: PlanStep): StepFact[] {
  const change = typeof step.change === 'object' ? step.change : undefined;
  const facts = [
    { name: text('planChanges'), words: change?.what },
    { name: text('planUndo'), words: change?.undo },
    { name: text('planLeaves'), words: step.leaves },
  ];
  return facts.filter((fact): fact is StepFact => Boolean(fact.words));
}

/** Tells a screen reader that a step has another state now, once, and nothing about the costs in between. */
function StateChanges(props: { steps: readonly PlanStep[] }) {
  const [heard, setHeard] = createSignal('');
  createEffect(
    () => props.steps.map(({ id, name, state }) => ({ id, name, state })),
    (steps, before) => {
      if (!before) return;
      const stateBefore = new Map(before.map(({ id, state }) => [id, state]));
      const changes = steps.flatMap(({ id, name, state }, index) => {
        const hasChanged = stateBefore.has(id) && stateBefore.get(id) !== state;
        if (!hasChanged || !state) return [];
        return [text('planHeard', { place: index + 1, count: steps.length, name, state: text(stateWords[state]) })];
      });
      if (changes.length > 0) setHeard(changes.join('. '));
    },
  );
  return (
    <p role="status" class={styles.heard}>
      {heard()}
    </p>
  );
}

export interface PlanFootProps {
  /** What the whole plan costs at most, and what is left: "At most 4.20 USD. 24.48 USD are left this month." */
  sum: string;
  /** What else counts for the whole plan: when it is done, and where the texts go. */
  notes?: readonly string[];
  /** Start, Change and Not now, or Pause and Stop once it runs. */
  actions?: JSX.Element;
}

/** What holds for the whole plan, beside what a person can do with it. */
export function PlanFoot(props: PlanFootProps) {
  return (
    <div class={styles.foot}>
      <div class={styles.total}>
        <p class={styles.sum}>{props.sum}</p>
        <For each={props.notes}>{(note) => <p class={styles.note}>{note}</p>}</For>
      </div>
      <Show when={props.actions}>
        <div class={styles.planActions}>{props.actions}</div>
      </Show>
    </div>
  );
}

export interface PlanListProps extends PlanFootProps {
  label: string;
  steps: readonly PlanStep[];
}

/** A plan somebody proposes, or one that runs: numbered steps, one sum, and what to do with it. */
export function PlanList(props: PlanListProps) {
  return (
    <div class={styles.room}>
      <ol class={styles.list} aria-label={props.label}>
        <For each={props.steps} keyed={(step) => step.id}>
          {(step, place) => (
            <li class={styles.step} data-step={step().state} aria-current={isInHand(step().state) ? 'step' : undefined}>
              <StepMark place={place() + 1} state={step().state} />
              <div class={styles.words}>
                <p class={styles.name}>{step().name}</p>
                <StepLine word={stateWord(step().state)} words={lineOf(step())} />
              </div>
              <Show when={step().cost}>
                <p class={styles.cost}>{step().cost}</p>
              </Show>
              <StepFacts facts={factsOf(step())} />
              <Show when={step().problem}>
                <p class={styles.problem}>{step().problem}</p>
              </Show>
              <Show when={step().action}>
                <div class={styles.stepActions}>{step().action}</div>
              </Show>
            </li>
          )}
        </For>
      </ol>
      <Show when={props.steps.some((step) => step.state)}>
        <StateChanges steps={props.steps} />
      </Show>
      <PlanFoot sum={props.sum} notes={props.notes} actions={props.actions} />
    </div>
  );
}
