// SPDX-License-Identifier: Apache-2.0
import { expect, type Page, test } from '@playwright/test';

async function rowsArrive(page: Page) {
  await expect(page.getByRole('heading', { name: 'Rows', level: 1 })).toBeVisible();
  await expect(page.locator('li#row-1')).toBeAttached();
}

test('a link to a row gives it the focus after a full load, once the late rows are there', async ({ page }) => {
  await page.goto('/kit/fragment/rows#row-24');
  await rowsArrive(page);
  await expect(page.locator('li:focus')).toHaveText('Row 24');
  await expect(page.locator('li#row-24')).toBeInViewport();
});

test('a link to a row gives it the focus after a move inside the app', async ({ page }) => {
  await page.goto('/kit/fragment');
  await page.evaluate(() => sessionStorage.setItem('kit-fragment-load', String(performance.timeOrigin)));
  await page.getByRole('link', { name: 'Open row 24' }).click();
  await expect(page).toHaveURL(/\/kit\/fragment\/rows#row-24$/);
  await rowsArrive(page);
  await expect(page.locator('li:focus')).toHaveText('Row 24');
  const sameDocument = await page.evaluate(() => sessionStorage.getItem('kit-fragment-load') === String(performance.timeOrigin));
  expect(sameDocument).toBe(true);
});

test('a redraw of the list leaves the focus and the scroll where the person put them', async ({ page }) => {
  await page.goto('/kit/fragment/rows#row-24');
  await rowsArrive(page);
  await expect(page.locator('li:focus')).toHaveText('Row 24');
  const addRow = page.getByRole('button', { name: 'Add a row' });
  await addRow.focus();
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.keyboard.press('Enter');
  await expect(page.locator('li#row-31')).toBeAttached();
  // Two frames: the helper waits for one before it moves anything.
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await expect(addRow).toBeFocused();
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
});
