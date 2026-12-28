// SPDX-License-Identifier: Apache-2.0
// The same plan while a person changes it: words, order and how much. The keys and the small menu of a step do the same,
// so nothing has to be dragged. The list calls nobody: it says what the person wants, and the page hands in the steps.
import type { JSX } from '@solidjs/web';
import { createEffect, createSignal, createUniqueId, For, Show } from 'solid-js';
import { Icon } from '../icon.tsx';
import { Menu } from '../primitives/menu.tsx';
import { text } from '../texts/texts.ts';
import { moveBetween, type PlanMove } from './plan-draft.ts';
import styles from './plan-editor.module.css';
import { factsOf, lineOf, PlanFoot, type PlanFootProps, type PlanStep, stateWord } from './plan-list.tsx';
import { StepFacts, StepLine, StepMark } from './step-parts.tsx';
import rows from './steps.module.css';

export interface PlanEditorProps extends PlanFootProps {
  label: string;
  steps: readonly PlanStep[];
  /** The fields of one step. `close` closes them again and gives the focus back to the step. */
  form: (step: () => PlanStep, close: () => void) => JSX.Element;
  /** The place is counted from 0. */
  onMove: (id: string, place: number) => void;
  onTakeOut: (id: string) => void;
  /** A person wants one more step behind this one, or at the end. The page asks which, and hands the longer list in. */
  onAdd: (behind?: string) => void;
  /** Brings back what stood before the last change. Left out while there is nothing to bring back. */
  onUndo?: () => void;
}

/** A step that ran, or runs now, stays as it is. */
const isFixed = (step: PlanStep) => step.state !== undefined && step.state !== 'not_started';

/** What a person wants of the step they hold. */
type Wish = 'open' | 'up' | 'down' | 'add' | 'take_out' | 'before' | 'after' | 'first' | 'last' | 'undo';

const keyWishes: Readonly<Record<string, Wish>> = {
  ArrowUp: 'before',
  ArrowDown: 'after',
  Home: 'first',
  End: 'last',
  '+': 'add',
  Delete: 'take_out',
  Backspace: 'take_out',
};

function wishOf(event: KeyboardEvent): Wish | undefined {
  const isUndo = (event.ctrlKey || event.metaKey) && !event.shiftKey && event.key.toLowerCase() === 'z';
  if (isUndo) return 'undo';
  if (event.ctrlKey || event.metaKey) return undefined;
  if (event.altKey) return { ArrowUp: 'up', ArrowDown: 'down' }[event.key] as Wish | undefined;
  return keyWishes[event.key];
}

const afterDrawing = (then: () => void) => requestAnimationFrame(() => requestAnimationFrame(then));

interface RowProps {
  step: PlanStep;
  place: number;
  count: number;
  /** The first place that can still change. */
  firstFree: number;
  isOpen: boolean;
  /** The one step that Tab leads to. The arrows lead to the others. */
  isHeld: boolean;
  form: PlanEditorProps['form'];
  onWish: (wish: Wish) => void;
  /** The same, chosen in the menu of the step. */
  onChoose: (wish: Wish) => void;
  onHold: () => void;
  onClose: () => void;
}

function StepMenu(props: RowProps) {
  const entries = () => [
    { id: 'open', label: text('planChange'), onSelect: () => props.onChoose('open') },
    { id: 'up', label: text('planMoveUp'), disabled: props.place <= props.firstFree, onSelect: () => props.onChoose('up') },
    { id: 'down', label: text('planMoveDown'), disabled: props.place === props.count - 1, onSelect: () => props.onChoose('down') },
    { id: 'add', label: text('planAddBelow'), opensDialog: true, onSelect: () => props.onChoose('add') },
    { id: 'take_out', label: text('planTakeOut'), onSelect: () => props.onChoose('take_out') },
  ];
  return (
    <Menu
      label={text('moreFor', { sentence: props.step.name })}
      trigger={
        <>
          <span class={styles.moreWord}>{text('moreChoices')}</span>
          <Icon name="chevron-right" class={styles.chevron} />
        </>
      }
      triggerClass={styles.more}
      triggerTabIndex={props.isHeld ? 0 : -1}
      placement="bottom-end"
      entries={entries()}
    />
  );
}

/** The words of a step are the button that opens its fields. */
function StepWords(props: RowProps & { formId: string }) {
  return (
    <div class={[rows.words, styles.words]}>
      <button
        type="button"
        class={styles.opener}
        data-opener={props.step.id}
        aria-expanded={props.isOpen ? 'true' : 'false'}
        aria-controls={props.isOpen ? props.formId : undefined}
        tabindex={props.isHeld ? 0 : -1}
        onClick={() => props.onWish('open')}
        onFocus={props.onHold}
      >
        <span class={rows.heard}>{text('planPlace', { place: props.place + 1, count: props.count })} </span>
        {props.step.name}
      </button>
      <StepLine words={lineOf(props.step)} />
    </div>
  );
}

function OpenRow(props: RowProps) {
  const formId = createUniqueId();
  return (
    <li class={[rows.step, styles.row]} data-open={props.isOpen || undefined}>
      <StepMark place={props.place + 1} />
      <StepWords {...props} formId={formId} />
      <Show when={props.step.cost}>
        <p class={rows.cost}>{props.step.cost}</p>
      </Show>
      <StepMenu {...props} />
      <StepFacts facts={factsOf(props.step)} />
      <Show when={props.step.problem}>
        <p class={rows.problem}>{props.step.problem}</p>
      </Show>
      <Show when={props.isOpen}>
        <div id={formId} class={styles.form} data-step-form={props.step.id}>
          {props.form(() => props.step, props.onClose)}
        </div>
      </Show>
    </li>
  );
}

function FixedRow(props: { step: PlanStep; place: number }) {
  return (
    <li class={rows.step} data-step={props.step.state}>
      <StepMark place={props.place + 1} state={props.step.state} />
      <div class={rows.words}>
        <p class={rows.name}>{props.step.name}</p>
        <StepLine word={stateWord(props.step.state)} words={lineOf(props.step)} />
      </div>
      <Show when={props.step.cost}>
        <p class={rows.cost}>{props.step.cost}</p>
      </Show>
      <StepFacts facts={factsOf(props.step)} />
    </li>
  );
}

function sentenceOf(move: PlanMove, name: string, isBack: boolean): string {
  if (move.kind === 'moved') return text('planMoved', { from: move.from, to: move.to });
  if (move.kind === 'taken_out') return text('planTakenOut', { place: move.place, name });
  return isBack ? text('planBack', { place: move.place, name }) : text('planAdded', { place: move.place });
}

/** A plan a person changes before they say yes, or the rest of one that waits. */
export function PlanEditor(props: PlanEditorProps) {
  let room: HTMLDivElement | undefined;
  let wasUndo = false;
  let wasChosen = false;
  // The new step whose first field the person writes in next. A dialog that asked for it still holds the focus then and
  // gives it back to where it came from, so the field takes it from there.
  let awaited: string | undefined;
  const hintId = createUniqueId();
  const [held, setHeld] = createSignal<string>();
  const [opened, setOpened] = createSignal<string>();
  const [said, say] = createSignal('');

  const ids = () => props.steps.map((step) => step.id);
  const firstFree = () => props.steps.findLastIndex(isFixed) + 1;
  const heldStep = () => {
    const id = held();
    if (id !== undefined && ids().includes(id)) return id;
    return props.steps[firstFree()]?.id;
  };
  const opener = (id: string | undefined) =>
    [...(room?.querySelectorAll<HTMLElement>('[data-opener]') ?? [])].find((button) => button.dataset.opener === id);
  const formOf = (id: string) =>
    [...(room?.querySelectorAll<HTMLElement>('[data-step-form]') ?? [])].find((form) => form.dataset.stepForm === id);

  function hold(id: string | undefined) {
    setHeld(id);
    opener(id)?.focus();
  }
  const focusField = (id: string) => formOf(id)?.querySelector<HTMLElement>('input, select, textarea, button')?.focus();
  function open(id: string) {
    setOpened(id);
    setHeld(id);
    afterDrawing(() => focusField(id));
  }
  function onFocusIn(event: FocusEvent) {
    const id = awaited;
    if (id === undefined || formOf(id)?.contains(event.target as Node)) return;
    awaited = undefined;
    focusField(id);
  }
  /** Whoever presses something decides from there on where the focus is. */
  function stopWaiting() {
    awaited = undefined;
  }
  function close(id: string) {
    setOpened(undefined);
    afterDrawing(() => opener(id)?.focus());
  }
  const menuButton = (id: string | undefined) => opener(id)?.closest('li')?.querySelector<HTMLElement>('[aria-haspopup]');
  /**
   * The focus stays with what the person works on: the words of the step, or its menu when they moved it there. It is
   * left alone when they are somewhere else by now.
   */
  function follow(id: string | undefined, isInMenu: boolean) {
    afterDrawing(() => {
      const active = document.activeElement;
      const isInTheirMenu = active?.closest('[role="menu"]');
      const isElsewhere = active !== document.body && !room?.contains(active) && !isInTheirMenu;
      if (isElsewhere || opener(id)?.closest('li')?.contains(active)) return;
      const target = isInMenu ? menuButton(id) : opener(id);
      (target ?? room?.querySelector<HTMLElement>('[data-add-step]'))?.focus();
    });
  }
  function undo() {
    wasUndo = true;
    wasChosen = false;
    props.onUndo?.();
  }

  createEffect(
    () => ({ order: ids(), names: new Map(props.steps.map((step) => [step.id, step.name])) }),
    (now, before) => {
      const isBack = wasUndo;
      wasUndo = false;
      const move = before && moveBetween(before.order, now.order, heldStep());
      if (!move) return;
      say(sentenceOf(move, now.names.get(move.id) ?? before.names.get(move.id) ?? '', isBack));
      if (move.kind === 'added' && !isBack) {
        awaited = move.id;
        open(move.id);
        return;
      }
      const next = move.kind === 'taken_out' ? now.order[Math.min(move.place, now.order.length) - 1] : move.id;
      setHeld(next);
      follow(next, wasChosen && move.kind === 'moved');
    },
  );

  function grant(wish: Wish, step: PlanStep, place: number, isChosen = false) {
    setHeld(step.id);
    wasChosen = isChosen;
    const last = props.steps.length - 1;
    const moveTo = (next: number) => {
      if (next >= firstFree() && next <= last) props.onMove(step.id, next);
    };
    const wishes: Record<Wish, () => void> = {
      open: () => (opened() === step.id ? close(step.id) : open(step.id)),
      up: () => moveTo(place - 1),
      down: () => moveTo(place + 1),
      add: () => props.onAdd(step.id),
      take_out: () => props.onTakeOut(step.id),
      before: () => hold(props.steps[Math.max(firstFree(), place - 1)]?.id),
      after: () => hold(props.steps[Math.min(last, place + 1)]?.id),
      first: () => hold(props.steps[firstFree()]?.id),
      last: () => hold(props.steps[last]?.id),
      undo,
    };
    wishes[wish]();
  }

  function onKeyDown(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    const inForm = target.closest<HTMLElement>('[data-step-form]')?.dataset.stepForm;
    if (event.key === 'Escape' && opened() !== undefined && !event.defaultPrevented) {
      event.preventDefault();
      close(opened() as string);
      return;
    }
    const id = target.dataset.opener;
    const place = props.steps.findIndex((step) => step.id === id);
    const step = props.steps[place];
    const wish = wishOf(event);
    if (inForm !== undefined || !step || !wish) return;
    event.preventDefault();
    grant(wish, step, place);
  }

  return (
    <div
      ref={(element) => {
        room = element;
      }}
      class={rows.room}
      onFocusIn={onFocusIn}
      onKeyDown={stopWaiting}
      onPointerDown={stopWaiting}
    >
      <ol class={rows.list} aria-label={props.label} aria-describedby={hintId} onKeyDown={onKeyDown}>
        <For each={props.steps} keyed={(step) => step.id}>
          {(step, place) => (
            <Show when={!isFixed(step())} fallback={<FixedRow step={step()} place={place()} />}>
              <OpenRow
                step={step()}
                place={place()}
                count={props.steps.length}
                firstFree={firstFree()}
                isOpen={opened() === step().id}
                isHeld={heldStep() === step().id}
                form={props.form}
                onWish={(wish) => grant(wish, step(), place())}
                onChoose={(wish) => grant(wish, step(), place(), true)}
                onHold={() => setHeld(step().id)}
                onClose={() => close(step().id)}
              />
            </Show>
          )}
        </For>
      </ol>
      <div class={styles.below}>
        <button type="button" data-add-step onClick={() => props.onAdd()}>
          {text('planAdd')}
        </button>
        <Show when={props.onUndo}>
          <button type="button" class="quiet" onClick={undo}>
            {text('undo')}
          </button>
        </Show>
        <p role="status" class={styles.said}>
          {said()}
        </p>
      </div>
      <p id={hintId} class={styles.hint}>
        {text('planKeys')}
      </p>
      <PlanFoot sum={props.sum} notes={props.notes} actions={props.actions} />
    </div>
  );
}
