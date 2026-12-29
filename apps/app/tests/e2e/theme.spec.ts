// SPDX-License-Identifier: Apache-2.0
// Light, dark or the device's: the choice holds on every page, before the first paint, and in print the paper stays white.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const address = '/projects/harbor-cafe/overview';
const body = (page: Page) => page.locator('body');
const chosen = (page: Page) => page.evaluate(() => document.documentElement.dataset.theme ?? 'system');
const toDark = (page: Page) => page.getByRole('button', { name: 'Switch to the dark theme' });
const toLight = (page: Page) => page.getByRole('button', { name: 'Switch to the light theme' });

test('sign-in keeps the theme choice on reload and fits a narrow screen', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 360, height: 760 });
  await page.emulateMedia({ colorScheme: 'light' });
  await openAs('providers');
  await toDark(page).click();
  await page.reload();
  await expect(toLight(page)).toBeVisible();
  expect(await chosen(page)).toBe('dark');
  await expect(page.getByRole('heading', { name: 'Open Marketing Platform' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Sign in with Ever ID' })).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
  await toLight(page).click();
  expect(await chosen(page)).toBe('light');
});

test('the button switches the theme, and the choice is there again before the page draws', async ({ page, openAs }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await openAs('key', address);
  await expect(body(page)).toHaveCSS('background-color', 'rgb(255, 255, 255)');
  await toDark(page).click();
  expect(await chosen(page)).toBe('dark');
  await expect(body(page)).toHaveCSS('background-color', 'rgb(17, 17, 19)');

  await page.reload();
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme)).toBe('dark');
  expect(await chosen(page)).toBe('dark');
  await toLight(page).click();
  expect(await chosen(page)).toBe('light');
  await expect(body(page)).toHaveCSS('background-color', 'rgb(255, 255, 255)');
});

test('the device decides until the person does, and then the person wins', async ({ page, openAs }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await openAs('key', address);
  expect(await chosen(page)).toBe('system');
  await expect(body(page)).toHaveCSS('background-color', 'rgb(17, 17, 19)');
  await toLight(page).click();
  await expect(body(page)).toHaveCSS('background-color', 'rgb(255, 255, 255)');
  await page.emulateMedia({ colorScheme: 'light' });
  await toDark(page).click();
  await expect(body(page)).toHaveCSS('background-color', 'rgb(17, 17, 19)');
});

for (const theme of ['light', 'dark'] as const) {
  test(`the chosen ${theme} theme has no serious accessibility finding, whatever the device`, async ({ page, openAs }) => {
    test.slow();
    await page.emulateMedia({ colorScheme: theme === 'dark' ? 'light' : 'dark' });
    await page.addInitScript((value) => localStorage.setItem('ever.theme', value), theme);
    await openAs('key', address);
    expect(await chosen(page)).toBe(theme);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await noSeriousFinding(page);
  });
}

test('a page chosen dark prints dark on white', async ({ page, openAs }) => {
  await page.addInitScript(() => localStorage.setItem('ever.theme', 'dark'));
  await openAs('key', '/kit/report');
  await page.emulateMedia({ media: 'print' });
  await expect(body(page)).toHaveCSS('background-color', 'rgb(255, 255, 255)');
  await expect(body(page)).toHaveCSS('color', 'rgb(24, 24, 27)');
});
