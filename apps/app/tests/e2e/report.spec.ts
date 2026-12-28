// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const colours = ['bg', 'surface', 'subtle', 'text', 'secondary', 'muted', 'border'];
const marks = ['ink', 'on-ink', 'accent', 'tint', 'error', 'good'];
const palette = [...colours, ...marks].map((name) => `--${name}`);
/** A4 paper in CSS pixels. */
const paper = { width: 794, height: 1123 };

function readStyles(page: Page, selector: string, names: string[]) {
  return page.locator(selector).first().evaluate((element, wanted) => {
    const styles = getComputedStyle(element);
    return wanted.map((name) => `${name}: ${styles.getPropertyValue(name)}`);
  }, names);
}

test.beforeEach(async ({ page }) => {
  await page.goto('/kit/report');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Green Bikes results report');
});

test('a report follows the theme on the screen and is dark on white on paper', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  const light = await readStyles(page, 'html', palette);
  await page.emulateMedia({ colorScheme: 'dark' });
  expect(await readStyles(page, 'html', palette)).not.toEqual(light);
  await page.emulateMedia({ colorScheme: 'dark', media: 'print' });
  expect(await readStyles(page, 'html', [...palette, 'color-scheme'])).toEqual([...light, 'color-scheme: light']);
  expect(await readStyles(page, 'body', ['background-color', 'color'])).toEqual([
    'background-color: rgb(255, 255, 255)',
    'color: rgb(24, 24, 27)',
  ]);
  expect(await readStyles(page, '.brand-letters', ['print-color-adjust'])).toEqual(['print-color-adjust: exact']);
});

test('the paper shows no buttons, and a long address breaks instead of leaving it', async ({ page }) => {
  const print = page.getByRole('button', { name: 'Print or save as PDF' });
  await expect(print).toBeVisible();
  await page.setViewportSize(paper);
  await page.emulateMedia({ media: 'print' });
  await expect(print).toBeHidden();
  await expect(page.getByRole('link', { name: 'Back to the kit' })).toBeHidden();
  const widest = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(widest).toBeLessThanOrEqual(paper.width);
  const table = await page.getByRole('table').boundingBox();
  expect(Math.round(table?.width ?? 0)).toBeLessThanOrEqual(paper.width);
});

test('on a phone only the table scrolls sideways', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  const widest = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(widest).toBe(375);
});

test('the button opens the print window', async ({ page }) => {
  await page.evaluate(() => {
    window.print = () => document.body.setAttribute('data-printed', 'yes');
  });
  await page.getByRole('button', { name: 'Print or save as PDF' }).click();
  await expect(page.locator('body')).toHaveAttribute('data-printed', 'yes');
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`a report has no serious accessibility finding in ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await noSeriousFinding(page);
  });
}
