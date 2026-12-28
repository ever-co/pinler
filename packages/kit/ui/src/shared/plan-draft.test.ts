// SPDX-License-Identifier: Apache-2.0
import { flush } from 'solid-js';
import { describe, expect, test } from 'vitest';
import { createPlanDraft, moveBetween, movedStep, withStep } from './plan-draft.ts';

const steps = ['read', 'pages', 'drafts', 'gaps'].map((id) => ({ id, name: `The step ${id}` }));
const idsOf = (list: readonly { id: string }[]) => list.map(({ id }) => id).join(' ');

describe('the order of a plan', () => {
  test.each([
    ['drafts', 0, 'drafts read pages gaps'],
    ['read', 3, 'pages drafts gaps read'],
    ['pages', 2, 'read drafts pages gaps'],
    ['pages', 1, 'read pages drafts gaps'],
    ['read', -1, 'read pages drafts gaps'],
    ['gaps', 4, 'read pages drafts gaps'],
    ['nobody', 0, 'read pages drafts gaps'],
  ])('%s goes to place %i: %s', (id, place, expected) => {
    expect(idsOf(movedStep(steps, id, place))).toBe(expected);
  });

  test('a new step stands behind the one a person chose, or at the end', () => {
    const extra = { id: 'extra', name: 'Something else' };
    expect(idsOf(withStep(steps, extra, 'read'))).toBe('read extra pages drafts gaps');
    expect(idsOf(withStep(steps, extra))).toBe('read pages drafts gaps extra');
  });
});

describe('a plan a person changes', () => {
  test('takes back one change after the other, and stops at the plan it began with', () => {
    const draft = createPlanDraft(steps);
    const after = (change: () => void) => {
      change();
      flush();
      return idsOf(draft.steps());
    };
    expect(draft.canUndo()).toBe(false);
    expect(after(() => draft.takeOut('pages'))).toBe('read drafts gaps');
    expect(after(() => draft.move('gaps', 0))).toBe('gaps read drafts');
    expect(after(() => draft.change('read', { name: 'Read what waits' }))).toBe('gaps read drafts');
    expect(draft.steps()[1]?.name).toBe('Read what waits');
    expect(after(draft.undo)).toBe('gaps read drafts');
    expect(draft.steps()[1]?.name).toBe('The step read');
    expect(after(draft.undo)).toBe('read drafts gaps');
    expect(after(draft.undo)).toBe('read pages drafts gaps');
    expect(draft.canUndo()).toBe(false);
    expect(after(draft.undo)).toBe('read pages drafts gaps');
  });

  test('a move that changes nothing leaves nothing to take back', () => {
    const draft = createPlanDraft(steps);
    draft.move('read', 0);
    draft.move('read', -1);
    flush();
    expect(draft.canUndo()).toBe(false);
  });
});

describe('what changed between two orders', () => {
  test.each([
    ['a b c', 'a c', undefined, { kind: 'taken_out', id: 'b', place: 2 }],
    ['a b c', 'a b x c', undefined, { kind: 'added', id: 'x', place: 3 }],
    ['a b c', 'a c b', 'c', { kind: 'moved', id: 'c', from: 3, to: 2 }],
    ['a b c', 'a c b', 'b', { kind: 'moved', id: 'b', from: 2, to: 3 }],
    ['a b c d', 'd a b c', undefined, { kind: 'moved', id: 'd', from: 4, to: 1 }],
    ['a b c', 'a b c', 'a', undefined],
  ])('from "%s" to "%s"', (before, after, held, expected) => {
    expect(moveBetween(before.split(' '), after.split(' '), held)).toEqual(expected);
  });
});
