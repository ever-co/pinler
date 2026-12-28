// SPDX-License-Identifier: Apache-2.0
// The App Launcher of the Ever apps, where it stands, and the preferences that move it.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { openMenu } from './menu.ts';

const address = '/projects/harbor-cafe/overview';
const opener = (page: Page) => page.getByRole('button', { name: 'Switch to another Ever platform or app' });
const menu = (page: Page) => page.getByRole('menu', { name: 'Apps' });

test('an installation that links to no Ever app shows no launcher, and the mark leads home', async ({ page, openAs }) => {
  await openAs('key', address);
  await expect(opener(page)).toHaveCount(0);
  await page.getByRole('link', { name: 'Ever Pinler' }).click();
  await expect(page).toHaveURL('/');
});

test('the Ever mark opens the Ever apps in their order, this one here and the others in this tab', async ({ page, openAs }) => {
  await openAs('ever-apps', address);
  await opener(page).focus();
  await page.keyboard.press('Enter');
  const items = menu(page).getByRole('menuitem');
  await expect(items.first()).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(items.nth(1)).toBeFocused();
  await expect(items).toHaveText([
    /^Ever Platform/,
    /^Ever Works/,
    /^Ever Teams/,
    /^Ever Gauzy/,
    /^Ever Rec/,
    /^Ever Traduora/,
    /^Ever Tech/,
    /^Ever Pinler/,
    /^Add/,
  ]);
  await expect(items.nth(7)).toHaveAttribute('aria-current', 'page');
  await expect(items.nth(7)).not.toHaveAttribute('href');
  await expect(items.nth(1)).toHaveAttribute('href', 'https://works.example.com');
  await expect(items.nth(1)).not.toHaveAttribute('target');
  await expect(items.nth(1)).toContainText('AI agents that run your business');
  await expect(page.getByRole('menuitem', { name: 'Add your own apps in Ever Platform' })).toHaveAttribute(
    'href',
    'https://platform.example.com/apps?add=app',
  );
  await page.keyboard.press('Escape');
  await expect(menu(page)).toBeHidden();
  await expect(opener(page)).toBeFocused();
});

for (const scheme of ['light', 'dark'] as const) {
  test(`the open launcher has no serious accessibility finding in ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('ever-apps', address);
    await opener(page).click();
    await expect(menu(page)).toBeVisible();
    await noSeriousFinding(page);
  });
}

test('Preferences move the launcher to the top bar or to a rail, and keep the choice', async ({ page, openAs }) => {
  await openAs('ever-apps', '/preferences');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Preferences');
  await page.getByRole('radio', { name: 'In the top bar' }).check();
  await expect(page.getByRole('banner').getByRole('button', { name: 'Switch to another Ever platform or app' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Ever Pinler' })).toBeVisible();

  await page.getByRole('radio', { name: 'As a rail beside the sidebar' }).check();
  const rail = page.getByRole('navigation', { name: 'Apps' });
  await expect(rail.getByRole('link', { name: 'Ever Teams' })).toHaveAttribute('href', 'https://teams.example.com');
  await expect(opener(page)).toHaveCount(0);
  await page.reload();
  await expect(rail).toBeVisible();
  await expect(page.getByRole('radio', { name: 'As a rail beside the sidebar' })).toBeChecked();

  await page.setViewportSize({ width: 375, height: 812 });
  await expect(rail).toBeHidden();
  await openMenu(page);
  await opener(page).click();
  await expect(page.getByRole('menuitem', { name: /^Ever Teams/ })).toHaveAttribute('href', 'https://teams.example.com');
  await noSeriousFinding(page);
});

test('Preferences choose the theme, and the system choice keeps nothing', async ({ page, openAs }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await openAs('key', '/preferences');
  await expect(page.getByRole('radio', { name: 'System' })).toBeChecked();
  await expect(page.getByRole('group', { name: 'App Launcher' })).toHaveCount(0);
  await page.getByRole('radio', { name: 'Dark' }).check();
  expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe('dark');
  await page.getByRole('button', { name: 'Switch to the light theme' }).click();
  await expect(page.getByRole('radio', { name: 'Light' })).toBeChecked();
  await page.getByRole('radio', { name: 'System' }).check();
  expect(await page.evaluate(() => localStorage.getItem('ever.theme'))).toBeNull();
});
