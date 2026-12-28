// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { userEvent } from 'vitest/browser';
import { Drawer, Link, LinkLayer } from '../index.ts';

// These tests press many times each, and on a machine that builds beside them a press alone can take seconds.
vi.setConfig({ testTimeout: 40_000 });

/** Stays on the page of the test. */
function stay(event: MouseEvent) {
  if (event.target instanceof Element && event.target.closest('a')) event.preventDefault();
}

beforeEach(() => document.addEventListener('click', stay, { capture: true }));
afterEach(() => {
  cleanup();
  document.removeEventListener('click', stay, { capture: true });
});

function Example() {
  const [open, setOpen] = createSignal(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Menu
      </button>
      <Drawer title="Pages" closeLabel="Close the pages" open={open()} onOpenChange={setOpen}>
        <Link href="/alerts">Alerts</Link>
        <button type="button">Fold</button>
        <LinkLayer label="Pages of the workspace" trigger="Workspace">
          <Link href="/account/team">Team</Link>
        </LinkLayer>
      </Drawer>
    </>
  );
}

const drawer = () => screen.queryByRole('dialog', { name: 'Pages' });
const layer = () => screen.queryByRole('dialog', { name: 'Pages of the workspace' });
const press = (role: string, name: string) => userEvent.click(screen.getByRole(role, { name }));

async function open() {
  render(() => <Example />);
  const opener = screen.getByRole('button', { name: 'Menu' });
  // With the keyboard, since Safari gives a button that is clicked no focus.
  opener.focus();
  await userEvent.keyboard('{Enter}');
  await expect.poll(drawer).not.toBeNull();
  return opener;
}

test('a link closes the drawer and gives the focus back, a button inside does not', async () => {
  const opener = await open();
  await press('button', 'Fold');
  expect(drawer()).not.toBeNull();
  await press('link', 'Alerts');
  await expect.poll(drawer).toBeNull();
  await expect.poll(() => document.activeElement).toBe(opener);
});

test('a layer opened from the drawer is there for a screen reader, and its link closes both', async () => {
  await open();
  await press('button', 'Workspace');
  // A role is found only where nothing hides the element from screen readers.
  await expect.poll(layer).not.toBeNull();
  expect(drawer()?.contains(layer())).toBe(true);
  await press('link', 'Team');
  await expect.poll(layer).toBeNull();
  await expect.poll(drawer).toBeNull();
});

test('Escape closes the layer first and the drawer after it', async () => {
  await open();
  await press('button', 'Workspace');
  await expect.poll(layer).not.toBeNull();
  await userEvent.keyboard('{Escape}');
  await expect.poll(layer).toBeNull();
  expect(drawer()).not.toBeNull();
  await userEvent.keyboard('{Escape}');
  await expect.poll(drawer).toBeNull();
});
