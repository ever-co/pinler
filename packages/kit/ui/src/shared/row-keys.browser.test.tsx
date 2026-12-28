// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, For } from 'solid-js';
import { afterEach, beforeAll, expect, test, vi } from 'vitest';
import { kitTexts, keysOfRow, RecordRow, RecordRows, rowsIn, TurnList, TurnRow } from '../index.ts';

beforeAll(() => kitTexts.load());
afterEach(cleanup);

test('a row of Your turn can be closed and put off by a key, and says nothing of its main button', async () => {
  const [mayDecide, setMayDecide] = createSignal(true);
  const onPutOff = vi.fn<(until: string) => void>();
  const onNotNeeded = vi.fn<() => void>();
  const choices = { people: [], onPutOff, onGive: () => undefined, onNotNeeded };
  const { container } = render(() => (
    <TurnList label="Your turn">
      <TurnRow
        icon="send"
        sentence="Send the form of Dev Tools Index yourself"
        part="Submissions"
        action={{ label: 'Approve', onAct: () => undefined }}
        choices={mayDecide() ? choices : undefined}
      />
    </TurnList>
  ));
  const [row] = rowsIn(container);
  if (!row) throw new Error('The row did not declare itself.');
  expect(row).toBe(screen.getByRole('listitem'));
  const keys = keysOfRow(row);
  expect(Object.keys(keys)).toEqual(['close', 'putOff']);
  keys.close?.();
  keys.putOff?.();
  expect(onNotNeeded).toHaveBeenCalledOnce();
  expect(onPutOff.mock.calls).toEqual([['tomorrow']]);

  setMayDecide(false);
  await expect.poll(() => keysOfRow(row)).toEqual({});
});

test('the rows come in the order of the page, also after a new one is put before them', async () => {
  const [names, setNames] = createSignal<readonly string[]>(['Ada', 'Ben']);
  const { container } = render(() => (
    <RecordRows label="Sources">
      <For each={names()}>{(name) => <RecordRow kind="source" name={name} always={{ read: 'Read today' }} />}</For>
    </RecordRows>
  ));
  const drawn = () => rowsIn(container).map((row) => row.textContent);
  expect(drawn()).toHaveLength(2);
  setNames(['Zoe', 'Ada', 'Ben']);
  await expect.poll(() => drawn().map((words) => words.replace(/Read today.*/, ''))).toEqual(['Zoe', 'Ada', 'Ben']);
});
