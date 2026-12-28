// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeAll, expect, test, vi } from 'vitest';
import { userEvent } from 'vitest/browser';
import { kitTexts, TurnList, type TurnPerson, TurnRow } from '../index.ts';

beforeAll(() => kitTexts.load());
afterEach(cleanup);

const mara = { id: 'mara', name: 'Mara Lind' };
const tomas = { id: 'tomas', name: 'Tomas Reyl' };

test('a person who left the list is no longer the one a row is given to', async () => {
  const [people, setPeople] = createSignal<readonly TurnPerson[]>([mara, tomas]);
  const onGive = vi.fn<(person: string) => void>();
  const nothing = () => undefined;
  render(() => (
    <TurnList label="Your turn">
      <TurnRow
        icon="send"
        sentence="Send the form of Dev Tools Index yourself"
        part="Submissions"
        action={{ label: 'Open the form', href: '/submissions' }}
        choices={{ people: people(), onPutOff: nothing, onGive, onNotNeeded: nothing }}
      />
    </TurnList>
  ));
  const openDialog = async () => {
    await userEvent.click(screen.getByRole('button', { name: /^More/ }));
    await userEvent.click(await screen.findByRole('menuitem', { name: /^Give to/ }));
    return (await screen.findByRole('combobox', { name: 'Person' })) as HTMLSelectElement;
  };
  await userEvent.selectOptions(await openDialog(), 'tomas');
  await userEvent.keyboard('{Escape}');
  await expect.poll(() => screen.queryByRole('dialog')).toBeNull();

  setPeople([mara]);
  const choice = await openDialog();
  expect(choice.value).toBe('mara');
  await userEvent.click(screen.getByRole('button', { name: 'Give' }));
  expect(onGive.mock.calls).toEqual([['mara']]);
});
