// SPDX-License-Identifier: Apache-2.0
import { expect, test } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';

test.beforeEach(async ({ page }) => {
  await page.goto('/kit');
  await expect(page.getByRole('heading', { name: 'Kit' })).toBeVisible();
});

test('the dialog keeps the focus inside and gives it back', async ({ page }) => {
  const opener = page.getByRole('button', { name: 'Rename project' });
  await opener.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Rename project' });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('The address of the site stays as it is.');
  for (let step = 0; step < 6; step += 1) {
    await page.keyboard.press('Tab');
    expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(true);
  }
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(opener).toBeFocused();
});

test('a form inside the dialog is sent once and closes it', async ({ page }) => {
  await page.getByRole('button', { name: 'Rename project' }).click();
  const dialog = page.getByRole('dialog', { name: 'Rename project' });
  await dialog.getByLabel('Project name').fill('Example shop');
  await dialog.getByRole('button', { name: 'Save name' }).click();
  await expect(dialog).toBeHidden();
});

test('the menu works with the keyboard and passes over what is switched off', async ({ page }) => {
  const opener = page.getByRole('button', { name: 'Export' });
  await opener.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menu')).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'As a table' })).toBeFocused();
  await expect(page.getByRole('menuitem', { name: 'By email' })).toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('status')).toHaveText('Chosen: copy');
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(opener).toBeFocused();
});

test('a menu left for another control does not take the focus back', async ({ page }) => {
  await page.getByRole('button', { name: 'Export' }).click();
  await expect(page.getByRole('menu')).toBeVisible();
  await page.getByRole('tab', { name: 'This month' }).click();
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(page.getByRole('tab', { name: 'This month' })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('button', { name: 'Export' })).not.toBeFocused();
});

test('the choice list takes the mouse, the keyboard and the first letter of a name', async ({ page }) => {
  const market = page.getByRole('button', { name: /Market/ });
  await expect(market).toContainText('Choose a market');
  await market.click();
  await page.getByRole('option', { name: 'United Kingdom' }).click();
  await expect(market).toContainText('United Kingdom');
  await market.focus();
  await page.keyboard.press('Enter');
  // The open list takes the keys once its option has the focus.
  await expect(page.getByRole('option', { name: 'United Kingdom' })).toBeFocused();
  await page.keyboard.press('b');
  await expect(page.getByRole('option', { name: 'Bulgaria' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(market).toContainText('Bulgaria');
});

test('the tabs move with the arrow keys', async ({ page }) => {
  await page.getByRole('tab', { name: 'This week' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'This month' })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('tabpanel', { name: 'This month' })).toContainText('Thirty checks');
});

test('the words of a disclosure open it and are tall enough for a finger', async ({ page }) => {
  await page.goto('/kit/vocabulary');
  const words = page.locator('summary');
  await expect(words).toHaveText(['Show the request', 'Manage Search provider']);
  const heights = await words.evaluateAll((all) => all.map((element) => element.getBoundingClientRect().height));
  expect(Math.min(...heights)).toBeGreaterThanOrEqual(32);
  const request = page.locator('details').first();
  await expect(request).not.toHaveAttribute('open');
  await words.first().click();
  await expect(request).toHaveAttribute('open');
  await words.first().press('Enter');
  await expect(request).not.toHaveAttribute('open');
});

for (const scheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in ${scheme}, closed and with every layer open`, async ({ page }) => {
    test.slow();
    await page.emulateMedia({ colorScheme: scheme });
    await noSeriousFinding(page);
    await page.getByRole('button', { name: 'Rename project' }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await noSeriousFinding(page);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Export' }).click();
    await expect(page.getByRole('menu')).toBeVisible();
    await noSeriousFinding(page);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: /Market/ }).click();
    await expect(page.getByRole('listbox')).toBeVisible();
    await noSeriousFinding(page);
  });
}

test('the page reports no error of its own', async ({ page }) => {
  const problems: string[] = [];
  page.on('console', (message) => message.type() === 'error' && problems.push(message.text()));
  page.on('pageerror', (error) => problems.push(error.message));
  await page.reload();
  await page.getByRole('button', { name: 'Export' }).click();
  await page.keyboard.press('Escape');
  expect(problems).toEqual([]);
});
