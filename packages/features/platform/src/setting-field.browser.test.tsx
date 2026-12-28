// SPDX-License-Identifier: Apache-2.0
import type { FormField } from '@ever-pinler/runtime-api-client/platform';
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeAll, expect, test } from 'vitest';
import { SettingField } from './setting-field.tsx';
import { platformTexts } from './texts/texts.ts';

beforeAll(() => platformTexts.load());
afterEach(cleanup);

const market: FormField = {
  name: 'market',
  label: 'Market',
  type: 'select',
  required: false,
  choices: [
    { value: 'US', label: 'United States' },
    { value: 'GB', label: 'United Kingdom' },
  ],
};

function draw(field: FormField, first: string | boolean) {
  const [value, setValue] = createSignal(first);
  const view = render(() => <SettingField field={field} value={value()} onChange={setValue} />);
  const select = view.getByLabelText(field.label) as HTMLSelectElement;
  const offered = () => [...select.options].map((option) => option.text);
  return { ...view, value, select, offered };
}

test('a choice that is not needed can be taken back', async () => {
  const { select, offered, value } = draw(market, 'GB');
  expect(offered()).toEqual(['None', 'United States', 'United Kingdom']);
  expect(select.value).toBe('GB');
  select.value = '';
  select.dispatchEvent(new Event('change', { bubbles: true }));
  await expect.poll(value).toBe('');
});

test('a choice that is needed asks for one, and only until there is one', async () => {
  const { select, offered } = draw({ ...market, required: true }, '');
  expect(offered()).toEqual(['Choose one', 'United States', 'United Kingdom']);
  expect(select.validity.valueMissing).toBe(true);
  select.value = 'US';
  select.dispatchEvent(new Event('change', { bubbles: true }));
  await expect.poll(offered).toEqual(['United States', 'United Kingdom']);
  expect(select.value).toBe('US');
});

test('a saved choice stays, also when the list does not offer it any more', () => {
  const { select, offered } = draw(market, 'BG');
  expect(offered()).toEqual(['BG', 'United States', 'United Kingdom']);
  expect(select.value).toBe('BG');
});
