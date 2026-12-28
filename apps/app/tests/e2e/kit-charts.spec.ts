// SPDX-License-Identifier: Apache-2.0
import { expect, test } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';

for (const scheme of ['light', 'dark'] as const) {
  test(`no accessibility finding among the charts in ${scheme}, also with a tooltip open`, async ({ page }) => {
    test.slow();
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/kit/charts');
    const trend = page.getByRole('slider', { name: 'Clicks' }).first();
    await expect(trend).toBeVisible();
    await noSeriousFinding(page);
    await trend.focus();
    await page.keyboard.press('Home');
    await expect(trend.locator('foreignObject')).toContainText(/Nov 20, 2026/);
    await noSeriousFinding(page);
  });

  test(`no accessibility finding in the table in ${scheme}, also with a layer open`, async ({ page }) => {
    test.slow();
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/kit/table');
    await expect(page.getByRole('table', { name: 'Keywords of example.com' })).toBeVisible();
    await noSeriousFinding(page);
    await page.getByRole('button', { name: 'Filter' }).first().click();
    await expect(page.getByRole('dialog', { name: 'Filter rows' })).toBeVisible();
    await noSeriousFinding(page);
  });
}

test('the pointer shows the values of a day, and a missing day is hatched', async ({ page }) => {
  await page.goto('/kit/charts');
  const trend = page.getByRole('slider', { name: 'Clicks' }).first();
  const box = await trend.boundingBox();
  if (!box) throw new Error('The chart is not drawn.');
  await trend.hover({ position: { x: box.width - 30, y: box.height / 2 } });
  await expect(trend.locator('foreignObject')).toContainText(/Dec 19, 2026/);
  await expect(trend.locator('rect[fill^="url(#"]')).toHaveCount(2);
});

test('the signs of a day are read with the keyboard, and one next to another never touch at phone width', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto('/kit/charts');
  const chart = page.getByRole('slider', { name: 'Sign-ups' });
  await expect(chart).toBeVisible();
  await expect(chart).toHaveAccessibleDescription(/Page up and page down/);
  await chart.focus();
  await page.keyboard.press('Home');
  await page.keyboard.press('PageUp');
  await expect(chart).toHaveAttribute('aria-valuetext', /Nov 24, 2026.*Letter 12 went to 214 people/);
  await page.keyboard.press('PageUp');
  await expect(chart).toHaveAttribute('aria-valuetext', /Dec 2, 2026.*Example Directory.*Example Tools.*Spring offer/);
  await expect(chart.locator('foreignObject li')).toHaveCount(3);
  await noSeriousFinding(page);
});

test('a chart prints with its table', async ({ page }) => {
  await page.goto('/kit/charts');
  await expect(page.getByRole('slider', { name: 'Clicks' }).first()).toBeVisible();
  await page.emulateMedia({ media: 'print' });
  const printed = page.getByRole('table', { name: 'Clicks' });
  await expect(printed).toBeVisible();
  await expect(printed.locator('tbody tr')).toHaveCount(30);
});

test('ten thousand rows scroll to the last one, and the phone width shows cards', async ({ page }) => {
  await page.goto('/kit/table');
  const table = page.getByRole('table', { name: 'Keywords of example.com' });
  await expect(table).toHaveAttribute('aria-rowcount', '10001');
  const region = page.getByRole('region', { name: 'Keywords of example.com' });
  await region.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
  });
  await expect(table.locator('tbody tr[aria-rowindex="10001"]')).toBeVisible();
  expect(await table.locator('tbody tr:not([aria-hidden])').count()).toBeLessThan(60);
  await page.setViewportSize({ width: 375, height: 812 });
  await expect(page.getByRole('button', { name: 'Show 50 more' }).first()).toBeVisible();
});
