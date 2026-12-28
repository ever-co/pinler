// SPDX-License-Identifier: Apache-2.0
// Waits for spec 024.
import { keys, test, expect, openPage } from '../frame/index.ts';

test('previews exact pack inputs and saves independent watch checks', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(keys.packs);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByLabel('Project name').fill('Pack acceptance');
  await page.getByLabel('Site domain').fill('store.example.org');
  await page.getByRole('button', { name: 'Create project' }).click();
  await openPage(page, 'watchlist');
  await page.getByText('Research packs', { exact: true }).click();
  await expect(page.getByText('store.example.org return policy', { exact: true })).toBeVisible();
  const packs = page.locator('details').filter({ has: page.getByLabel('Choose a pack') });
  await expect(packs.getByText(/Setup required/).first()).toBeVisible();
  await page.getByLabel('Choose a pack').selectOption('search-es');
  await expect(page.getByText(/This pack requires ES/)).toBeVisible();
  await page.getByLabel('Choose a pack').selectOption('retail-discovery');
  await packs.screenshot({ path: test.info().outputPath('packs-desktop.png') });
  await page.setViewportSize({ width: 320, height: 800 });
  await packs.screenshot({ path: test.info().outputPath('packs-mobile.png') });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  await page.getByRole('button', { name: 'Add 3 checks to Watchlist' }).click();
  await expect(page.getByText('3 checks added to the Watchlist.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'All checks saved' })).toBeDisabled();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Run now' })).toHaveCount(3);
  await expect(page.getByText('Set schedule', { exact: true })).toHaveCount(3);
});
