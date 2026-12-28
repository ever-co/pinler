// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, flush } from 'solid-js';
import { afterEach, expect, test } from 'vitest';
import { ChoiceList } from '../index.ts';
import { untilDrawn } from './pictures.ts';

afterEach(cleanup);

const markets = [
  { value: 'BE', label: 'Belgium' },
  { value: 'BG', label: 'Bulgaria' },
  { value: 'BI', label: 'Burundi' },
];

function Example() {
  const [market, setMarket] = createSignal<string | null>(null);
  return (
    <ChoiceList label="Market" placeholder="Choose a market" value={market()} onChange={setMarket} choices={markets} />
  );
}

function press(key: string) {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
  document.activeElement?.dispatchEvent(event);
  flush();
}

// The list forgets the letters after a pause of half a second, so they come without one here.
test('letters typed without a pause find one name among similar ones', async () => {
  render(() => <Example />);
  const trigger = screen.getByRole('button', { name: /Market/ });
  trigger.focus();
  press('Enter');
  const list = await screen.findByRole('listbox');
  await untilDrawn(() => expect(list.contains(document.activeElement)).toBe(true));
  for (const letter of 'bur') press(letter);
  await untilDrawn(() => expect(document.activeElement?.textContent).toBe('Burundi'));
  press('Enter');
  await untilDrawn(() => expect(trigger.textContent).toContain('Burundi'));
});
