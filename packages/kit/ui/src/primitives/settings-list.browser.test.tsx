// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, test } from 'vitest';
import { SettingsList, SettingsRow } from '../index.ts';

afterEach(cleanup);

function Example() {
  return (
    <SettingsList label="Sign-in methods">
      <SettingsRow
        icon="key-round"
        name="Passkey"
        line="Added on 2 December 2026"
        action={
          <button type="button" class="quiet">
            Remove
          </button>
        }
      />
      <SettingsRow name="Email link" line="Sent to owner@example.com" />
    </SettingsList>
  );
}

test('lists each setting with its line, and its one action at the end of the row', () => {
  render(() => <Example />);
  const list = screen.getByRole('list', { name: 'Sign-in methods' });
  const rows = screen.getAllByRole('listitem');
  expect(list.contains(rows[0] ?? null)).toBe(true);
  expect(rows.map((row) => row.textContent)).toEqual([
    'PasskeyAdded on 2 December 2026Remove',
    'Email linkSent to owner@example.com',
  ]);
  const first = rows[0]?.getBoundingClientRect();
  const action = screen.getByRole('button', { name: 'Remove' }).getBoundingClientRect();
  if (!first) throw new Error('no row');
  expect(first.right - action.right).toBeLessThanOrEqual(17);
});

test('puts the action under the text when the row is narrow', () => {
  render(() => (
    <div style={{ width: '280px' }}>
      <Example />
    </div>
  ));
  const name = screen.getByText('Passkey').getBoundingClientRect();
  const action = screen.getByRole('button', { name: 'Remove' }).getBoundingClientRect();
  expect(action.top).toBeGreaterThan(name.bottom);
});
