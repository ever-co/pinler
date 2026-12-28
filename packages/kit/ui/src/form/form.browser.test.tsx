// SPDX-License-Identifier: Apache-2.0
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, test, vi } from 'vitest';
import { Field, focusFirstProblem, Switch } from '../index.ts';

afterEach(cleanup);

test('a switch asks and shows what is true', async () => {
  const [on, setOn] = createSignal(false);
  const asked = vi.fn<(wanted: boolean) => void>();
  const { getByRole } = render(() => <Switch label="Reports" on={on()} onSwitch={asked} />);
  const control = getByRole('switch', { name: 'Reports' }) as HTMLInputElement;
  control.click();
  expect(asked).toHaveBeenLastCalledWith(true);
  expect(control.checked).toBe(false);
  setOn(true);
  await expect.poll(() => control.checked).toBe(true);
  control.click();
  expect(asked).toHaveBeenLastCalledWith(false);
  expect(control.checked).toBe(true);
});

test('a field ties its label, its help and its problem to the control', async () => {
  const [problem, setProblem] = createSignal<string>();
  const { getByLabelText, container } = render(() => (
    <form>
      <Field label="Site" note="Optional" help="Without https." problem={problem()}>
        {(control) => (
          <input id={control.id} aria-describedby={control.describedBy} aria-invalid={control.invalid} />
        )}
      </Field>
    </form>
  ));
  const input = getByLabelText('Site');
  const told = () => {
    const ids = (input.getAttribute('aria-describedby') ?? '').split(' ');
    return ids.map((id) => document.getElementById(id)?.textContent);
  };
  expect(told()).toEqual(['Optional', 'Without https.']);
  expect(input.hasAttribute('aria-invalid')).toBe(false);
  setProblem('It must be filled in.');
  await expect.poll(told).toEqual(['It must be filled in.', 'Optional', 'Without https.']);
  expect(input.getAttribute('aria-invalid')).toBe('true');
  const form = container.querySelector('form');
  if (form) focusFirstProblem(form);
  expect(document.activeElement).toBe(input);
});
