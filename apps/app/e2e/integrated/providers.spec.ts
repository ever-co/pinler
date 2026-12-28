// SPDX-License-Identifier: Apache-2.0
// Waits for spec 024.
import { keys, test, expect } from '../frame/index.ts';

test('sets up a tenant provider without calling its supplier', async ({ page }) => {
  await page.goto('/providers');
  await page.getByLabel('Workspace access key').fill(keys.fixture);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const row = page.locator('#provider-serpapi');
  await row.getByText('Manage SerpApi', { exact: true }).click();
  const apiKey = row.getByLabel(/API key/);
  await expect(apiKey).toHaveAttribute('type', 'password');
  await apiKey.fill('sample-for-local-config-test');
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(row.getByText(/Saved · enter a value to replace/)).toBeVisible();
  await expect(apiKey).toHaveValue('');
  await expect(row.getByText('ready', { exact: true })).toBeVisible();
  await row.getByRole('button', { name: 'Disable provider' }).click();
  await expect(row.getByText('Disabled for this workspace')).toBeVisible();
  await row.getByRole('button', { name: 'Enable provider' }).click();
  await expect(row.getByText('ready', { exact: true })).toBeVisible();
  await page.reload();
  await row.getByText('Manage SerpApi', { exact: true }).click();
  await expect(apiKey).toHaveValue('');
  await expect(row.getByText(/Saved · enter a value to replace/)).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await row.screenshot({ path: test.info().outputPath('provider-mobile.png') });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await row.getByRole('button', { name: 'Disconnect provider' }).click();
  await row.getByRole('button', { name: 'Confirm disconnect' }).click();
  await expect(row.getByText('Disabled for this workspace')).toBeVisible();
  await expect(row.getByText(/Saved · enter a value to replace/)).toHaveCount(0);
});
