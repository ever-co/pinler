// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';
import { Menu } from '../index.ts';

const opened: string[] = [];

/** Notes where a link leads and stays on the page of the test. */
function note(event: MouseEvent) {
  const link = event.target instanceof Element && event.target.closest('a');
  if (!link) return;
  event.preventDefault();
  opened.push(link.getAttribute('href') ?? '');
}

beforeEach(() => {
  opened.length = 0;
  document.addEventListener('click', note);
});
afterEach(() => {
  cleanup();
  document.removeEventListener('click', note);
});

function MoreMenu() {
  return (
    <Menu
      label="More"
      entries={[
        { id: 'cost', label: 'Cost', href: '/projects/example-shop/visibility/cost' },
        { id: 'settings', label: 'Settings', href: '/projects/example-shop/visibility/settings' },
      ]}
    />
  );
}

test('an entry that leads to a page is a link inside the app', async () => {
  render(() => <MoreMenu />);
  await userEvent.click(screen.getByRole('button', { name: 'More' }));
  const entry = await screen.findByRole('menuitem', { name: 'Cost' });
  expect(entry.tagName).toBe('A');
  expect(entry.hasAttribute('link')).toBe(true);
});

test('a click, Enter and the space bar each open the page once and close the menu', async () => {
  render(() => <MoreMenu />);
  const opener = screen.getByRole('button', { name: 'More' });
  await userEvent.click(opener);
  await userEvent.click(await screen.findByRole('menuitem', { name: 'Settings' }));
  await expect.poll(() => screen.queryByRole('menu')).toBeNull();
  for (const key of ['{Enter}', ' ']) {
    opener.focus();
    await userEvent.keyboard('{Enter}');
    await expect.poll(() => document.activeElement?.textContent).toBe('Cost');
    await userEvent.keyboard(key);
    await expect.poll(() => screen.queryByRole('menu')).toBeNull();
    await expect.poll(() => document.activeElement).toBe(opener);
  }
  expect(opened).toEqual([
    '/projects/example-shop/visibility/settings',
    '/projects/example-shop/visibility/cost',
    '/projects/example-shop/visibility/cost',
  ]);
});

test('an entry that opens a dialog runs once the button has the focus again, so the dialog gives it back there', async () => {
  const focused: (Element | null)[] = [];
  const entry = { id: 'give', label: 'Give to…', opensDialog: true, onSelect: () => focused.push(document.activeElement) };
  render(() => <Menu label="More" entries={[entry]} />);
  const opener = screen.getByRole('button', { name: 'More' });
  await userEvent.click(opener);
  await userEvent.click(await screen.findByRole('menuitem', { name: 'Give to…' }));
  await expect.poll(() => focused).toEqual([opener]);
});
