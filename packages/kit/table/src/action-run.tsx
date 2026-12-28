// SPDX-License-Identifier: Apache-2.0
// An action on many rows: what it will do before it begins, how far it is, and what came of it. The server does the
// work, so a person may leave the page and find the run again.
import { CountBar, kitTexts } from '@ever-pinler/kit-ui';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { createEffect, createSignal, For, Match, Show, Switch } from 'solid-js';
import styles from './action-run.module.css';

const { text } = kitTexts;

/** Rows an action leaves out before it begins, with the reason: "they have the tag already". */
export interface LeftOut {
  count: number;
  why: string;
}

/** A row the server refused, by its name and with the reason. */
export interface RefusedRow {
  name: string;
  why: string;
}

interface Tally {
  done: number;
  leftOut: number;
  failed: number;
}

export type ActionState =
  | {
      kind: 'asking';
      /** What changes, with the number: "41,102 people get the tag Trial." */
      sentence: string;
      /** The names of up to five rows it changes. */
      examples: readonly string[];
      leftOut: readonly LeftOut[];
      /** The button that begins it, which names the number once more: "Add the tag to 41,102 people". */
      start: string;
    }
  | ({ kind: 'working'; of: number } & Tally)
  | ({
      kind: 'finished';
      wasStopped?: boolean;
      refused: readonly RefusedRow[];
      /** The last day on which it can be undone, in words. Without it there is no way back. */
      undoUntil?: string;
    } & Tally)
  | {
      kind: 'undone';
      count: number;
      /** What was not given back, and why: "3 were changed by hand and stay." */
      stays?: string;
    };

export interface ActionRunProps {
  /** The action in the words of its button: "Add the tag Trial". */
  name: string;
  state: ActionState;
  /** An answer of the server is awaited, so no button works. */
  isBusy?: boolean;
  onStart: () => void;
  onStop: () => void;
  onUndo: () => void;
  /** Puts the panel away: before the action begins it calls it off, later it only closes the result. */
  onClose: () => void;
}

const refusedAtFirst = 5;

const number = (value: number) => inBrowserLanguage.number(value);

function tallyWords({ leftOut, failed }: Tally): string[] {
  const words: string[] = [];
  if (leftOut > 0) words.push(text('leftOutCount', { count: number(leftOut) }));
  if (failed > 0) words.push(text('failedCount', { count: number(failed) }));
  return words;
}

function resultWords(state: Extract<ActionState, { kind: 'finished' }>): string {
  const words = [text('doneCount', { count: number(state.done) }), ...tallyWords(state)];
  return state.wasStopped ? [text('stoppedRun'), ...words].join(' · ') : words.join(' · ');
}

/** What a screen reader hears when the run goes from one state to the next. A moving count is never read out. */
function heard(state: ActionState): string {
  if (state.kind === 'working') return text('runWorks');
  if (state.kind === 'finished') return resultWords(state);
  if (state.kind === 'undone') return text('undoneCount', { count: number(state.count) });
  return '';
}

function Asking(props: { state: Extract<ActionState, { kind: 'asking' }>; run: ActionRunProps }) {
  return (
    <>
      <p>{props.state.sentence}</p>
      <Show when={props.state.examples.length > 0}>
        <p class={styles.quiet}>{text('amongThem', { names: props.state.examples.join(', ') })}</p>
      </Show>
      <For each={props.state.leftOut}>
        {(left) => <p class={styles.quiet}>{text('leftOutWhy', { count: number(left.count), why: left.why })}</p>}
      </For>
      <div class={styles.buttons}>
        <button type="button" class="primary" disabled={props.run.isBusy} onClick={() => props.run.onStart()}>
          {props.state.start}
        </button>
        <button type="button" disabled={props.run.isBusy} onClick={() => props.run.onClose()}>
          {text('cancel')}
        </button>
      </div>
    </>
  );
}

function Working(props: { state: Extract<ActionState, { kind: 'working' }>; run: ActionRunProps }) {
  return (
    <>
      <CountBar done={props.state.done} of={props.state.of} what={text('ofRunDone')} />
      <p class={styles.quiet}>{[...tallyWords(props.state), text('runGoesOn')].join(' · ')}</p>
      <div class={styles.buttons}>
        <button type="button" disabled={props.run.isBusy} onClick={() => props.run.onStop()}>
          {text('stop')}
        </button>
      </div>
    </>
  );
}

function RefusedRows(props: { rows: readonly RefusedRow[] }) {
  const [showsAll, setShowsAll] = createSignal(false);
  const shown = () => (showsAll() ? props.rows : props.rows.slice(0, refusedAtFirst));
  return (
    <>
      <ul class={styles.refused} aria-label={text('refusedRows')}>
        <For each={shown()}>
          {(row) => (
            <li>
              <strong>{row.name}</strong> {row.why}
            </li>
          )}
        </For>
      </ul>
      <Show when={props.rows.length > shown().length}>
        <button type="button" class="text-button" onClick={() => setShowsAll(true)}>
          {text('showAll', { count: number(props.rows.length) })}
        </button>
      </Show>
    </>
  );
}

function Finished(props: { state: Extract<ActionState, { kind: 'finished' }>; run: ActionRunProps }) {
  return (
    <>
      <p>{resultWords(props.state)}</p>
      <Show when={props.state.refused.length > 0}>
        <RefusedRows rows={props.state.refused} />
      </Show>
      <Show when={props.state.undoUntil}>{(day) => <p class={styles.quiet}>{text('undoUntil', { day: day() })}</p>}</Show>
      <div class={styles.buttons}>
        <Show when={props.state.undoUntil}>
          <button type="button" disabled={props.run.isBusy} onClick={() => props.run.onUndo()}>
            {text('undo')}
          </button>
        </Show>
        <button type="button" onClick={() => props.run.onClose()}>
          {text('close')}
        </button>
      </div>
    </>
  );
}

function Undone(props: { state: Extract<ActionState, { kind: 'undone' }>; run: ActionRunProps }) {
  return (
    <>
      <p>{[text('undoneCount', { count: number(props.state.count) }), props.state.stays].filter(Boolean).join(' · ')}</p>
      <div class={styles.buttons}>
        <button type="button" onClick={() => props.run.onClose()}>
          {text('close')}
        </button>
      </div>
    </>
  );
}

/** One action on many rows, from the question to its result. `wasPressed` says that a person began it just now. */
export function ActionRun(props: ActionRunProps & { wasPressed?: boolean }) {
  let panel: HTMLElement | undefined;
  // The button that was pressed is gone with the state it belonged to. The focus stays with the run, and is left alone
  // when the person works somewhere else by now, or when the page found a run that began before.
  createEffect(
    () => props.state.kind,
    (_kind, before) => {
      if (before === undefined && !props.wasPressed) return;
      const isLost = document.activeElement === document.body || panel?.contains(document.activeElement);
      if (isLost) panel?.focus({ preventScroll: true });
    },
  );
  const stateOf = <Kind extends ActionState['kind']>(kind: Kind) =>
    props.state.kind === kind ? (props.state as Extract<ActionState, { kind: Kind }>) : undefined;
  return (
    <section
      ref={(element) => {
        panel = element;
      }}
      class={styles.run}
      aria-label={props.name}
      data-run={props.state.kind}
      tabindex="-1"
    >
      <strong class={styles.name}>{props.name}</strong>
      <p role="status" class={styles.heard}>
        {heard(props.state)}
      </p>
      <Switch>
        <Match when={stateOf('asking')}>{(state) => <Asking state={state()} run={props} />}</Match>
        <Match when={stateOf('working')}>{(state) => <Working state={state()} run={props} />}</Match>
        <Match when={stateOf('finished')}>{(state) => <Finished state={state()} run={props} />}</Match>
        <Match when={stateOf('undone')}>{(state) => <Undone state={state()} run={props} />}</Match>
      </Switch>
    </section>
  );
}
