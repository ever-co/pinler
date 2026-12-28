// SPDX-License-Identifier: Apache-2.0
// Waits for spec 026.
import { addresses, keys, expect, test, openPage } from '../frame/index.ts';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';

test('subscribes from project navigation, opens failed-run evidence and reads an alert', async ({ page }) => {
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  const project = await page.request.post(api, {
    headers,
    data: { name: 'Monitoring desk', domain: 'example.org' },
  });
  expect(project.ok()).toBe(true);
  const { id } = await project.json();
  await page.goto('/projects/' + id + '/overview');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await openPage(page, 'alerts');
  await expect(page.getByRole('heading', { name: 'Newest alerts' })).toBeVisible();
  const screenshots = process.env.PINLER_ALERT_SCREENSHOTS;
  if (screenshots) {
    await mkdir(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, 'empty-desktop.png'), fullPage: true });
  }
  await page.getByRole('button', { name: 'Enable rule', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Pause', exact: true })).toBeVisible();
  const collection = await page.request.post(api + '/' + id + '/runs', {
    headers,
    data: { providerId: 'page-audit', capability: 'audit', input: { html: '' } },
  });
  expect(collection.status()).toBe(202);
  const { id: runId } = await collection.json();
  await expect(page.getByRole('heading', { name: 'Research check failed' })).toBeVisible({ timeout: 30000 });
  if (screenshots)
    await page.screenshot({ path: path.join(screenshots, 'inbox-desktop.png'), fullPage: true });
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByRole('button', { name: 'Mark read' })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  if (screenshots)
    await page.screenshot({ path: path.join(screenshots, 'inbox-mobile.png'), fullPage: true });
  await page.getByRole('button', { name: 'Mark read' }).click();
  await expect(page.getByText('Unread', { exact: true })).toHaveCount(0);
  await page.getByRole('link', { name: 'Run evidence' }).click();
  await expect(page).toHaveURL(new RegExp('/projects/' + id + '/runs/' + runId + '$'));
});
