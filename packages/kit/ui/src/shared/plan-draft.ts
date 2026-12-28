// SPDX-License-Identifier: Apache-2.0
// The steps of a plan while a person changes them: every change can be taken back, and the list says what moved.
import { createSignal } from 'solid-js';

interface Named {
  readonly id: string;
}

export interface PlanDraft<Step extends Named> {
  steps: () => readonly Step[];
  /** Puts a step at another place, counted from 0. */
  move: (id: string, place: number) => void;
  takeOut: (id: string) => void;
  /** Adds a step behind another one, or at the end. */
  add: (step: Step, behind?: string) => void;
  change: (id: string, values: Partial<Step>) => void;
  canUndo: () => boolean;
  /** Brings back the steps as they stood before the last change. */
  undo: () => void;
}

export function movedStep<Step extends Named>(steps: readonly Step[], id: string, place: number): readonly Step[] {
  const from = steps.findIndex((step) => step.id === id);
  const step = steps[from];
  const isSamePlace = place === from;
  if (!step || isSamePlace || place < 0 || place >= steps.length) return steps;
  return steps.toSpliced(from, 1).toSpliced(place, 0, step);
}

export function withStep<Step extends Named>(steps: readonly Step[], step: Step, behind?: string): readonly Step[] {
  const before = steps.findIndex(({ id }) => id === behind);
  const place = before === -1 ? steps.length : before + 1;
  return steps.toSpliced(place, 0, step);
}

export function createPlanDraft<Step extends Named>(first: readonly Step[]): PlanDraft<Step> {
  const [versions, setVersions] = createSignal<readonly (readonly Step[])[]>([first]);
  const latest = (all: readonly (readonly Step[])[]) => all.at(-1) ?? first;
  const next = (changed: (steps: readonly Step[]) => readonly Step[]) =>
    setVersions((all) => {
      const steps = latest(all);
      const result = changed(steps);
      return result === steps ? all : [...all, result];
    });
  return {
    steps: () => latest(versions()),
    move: (id, place) => next((steps) => movedStep(steps, id, place)),
    takeOut: (id) => next((steps) => steps.filter((step) => step.id !== id)),
    add: (step, behind) => next((steps) => withStep(steps, step, behind)),
    change: (id, values) => next((steps) => steps.map((step) => (step.id === id ? { ...step, ...values } : step))),
    canUndo: () => versions().length > 1,
    undo: () => setVersions((all) => (all.length > 1 ? all.slice(0, -1) : all)),
  };
}

/** What a person did to the list, with places counted from 1 as they stand beside the steps. */
export type PlanMove =
  | { kind: 'added'; id: string; place: number }
  | { kind: 'taken_out'; id: string; place: number }
  | { kind: 'moved'; id: string; from: number; to: number };

/**
 * What changed from one order to the next. When two neighbours change places either of them may have moved, so the
 * step a person holds counts as the one that did.
 */
export function moveBetween(before: readonly string[], after: readonly string[], held?: string): PlanMove | undefined {
  const added = after.find((id) => !before.includes(id));
  if (added !== undefined) return { kind: 'added', id: added, place: after.indexOf(added) + 1 };
  const gone = before.find((id) => !after.includes(id));
  if (gone !== undefined) return { kind: 'taken_out', id: gone, place: before.indexOf(gone) + 1 };
  const distance = (id: string) => Math.abs(before.indexOf(id) - after.indexOf(id));
  const candidates = after.filter((id) => distance(id) > 0).sort((one, other) => distance(other) - distance(one));
  const id = candidates.find((one) => one === held) ?? candidates[0];
  if (id === undefined) return undefined;
  return { kind: 'moved', id, from: before.indexOf(id) + 1, to: after.indexOf(id) + 1 };
}
