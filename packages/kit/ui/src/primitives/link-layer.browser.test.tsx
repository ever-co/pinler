// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { userEvent } from 'vitest/browser';
import { Link, LinkLayer } from '../index.ts';

// These tests press many times each, and on a machine that builds beside them a press alone can take seconds.
vi.setConfig({ testTimeout: 40_000 });

const pressed: string[] = [];

/** Notes what was pressed and stays on the page of the test. */
function note(event: MouseEvent) {
  const entry = event.target instanceof Element && event.target.closest('[role="dialog"] :is(a, button)');
  if (!entry) return;
  event.preventDefault();
  pressed.push(entry.textContent ?? '');
}

beforeEach(() => {
  pressed.length = 0;
  document.addEventListener('click', note, { capture: true });
});
afterEach(() => {
  cleanup();
  document.removeEventListener('click', note, { capture: true });
});

function Example() {
  return (
    <LinkLayer label="Pages of the workspace" trigger="Workspace">
      <label>
        Name <input />
      </label>
      <Link href="/account/team">Team</Link>
      <button type="button">Leave</button>
    </LinkLayer>
  );
}

const layer = () => screen.queryByRole('dialog', { name: 'Pages of the workspace' });

async function open() {
  const opener = screen.getByRole('button', { name: 'Workspace' });
  await userEvent.click(opener);
  await expect.poll(layer).not.toBeNull();
  return opener;
}

test('a link or a button inside closes the layer, and a field does not', async () => {
  render(() => <Example />);
  await open();
  await userEvent.click(screen.getByRole('textbox', { name: 'Name' }));
  expect(layer()).not.toBeNull();
  await userEvent.click(screen.getByRole('link', { name: 'Team' }));
  await expect.poll(layer).toBeNull();
  await open();
  await userEvent.click(screen.getByRole('button', { name: 'Leave' }));
  await expect.poll(layer).toBeNull();
  expect(pressed).toEqual(['Team', 'Leave']);
});

test('a link opened somewhere else leaves the layer open', async () => {
  render(() => <Example />);
  await open();
  await userEvent.click(screen.getByRole('link', { name: 'Team' }), { modifiers: ['ControlOrMeta'] });
  expect(pressed).toEqual(['Team']);
  expect(layer()).not.toBeNull();
});

test('Escape closes the layer, and the focus is back at its button', async () => {
  render(() => <Example />);
  const opener = await open();
  await userEvent.keyboard('{Escape}');
  await expect.poll(layer).toBeNull();
  await expect.poll(() => document.activeElement).toBe(opener);
});
