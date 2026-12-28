// SPDX-License-Identifier: Apache-2.0
// Waits for spec 024.
import { disconnect, expect, keys, openPage, test } from '../frame/index.ts';

test('connect, create a project, collect evidence, prepare a brief and manage a schedule', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(keys.fixture);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByLabel('Project name').fill('Test workspace');
  await page.getByLabel('Site domain').fill('example.org');
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page.getByRole('heading', { name: 'Overview', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await chat.getByLabel('Send my questions to the workspace model').check();
  await chat.getByLabel('Research question').fill('Find recent research');
  await chat.getByRole('button', { name: 'Ask Ever SI' }).click();
  await expect(chat.getByText('This project has no recorded research runs.')).toBeVisible();
  await chat.getByLabel('Research question').fill('Start a new audit');
  await chat.getByRole('button', { name: 'Ask Ever SI' }).click();
  await expect(chat.getByRole('button', { name: 'Estimate run' })).toBeVisible();
  await expect(chat.getByRole('button', { name: 'Confirm research run' })).toHaveCount(0);
  await chat.getByLabel('Research question').fill('invalid response');
  await chat.getByRole('button', { name: 'Ask Ever SI' }).click();
  await expect(chat.getByText(/could not select a research operation/)).toBeVisible();
  await chat.getByRole('button', { name: 'Close Ever SI' }).click();
  await openPage(page, 'research');
  await page.getByLabel('Page URL').fill('https://example.org/');
  await page.getByRole('button', { name: 'Run research' }).click();
  await expect(page.getByRole('heading', { name: 'Run evidence' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Evidence 1' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'example.org', exact: true })).toHaveAttribute(
    'href',
    'https://example.org/'
  );
  await page.screenshot({ path: test.info().outputPath('run-evidence-desktop.png'), fullPage: true });
  await page.getByRole('button', { name: 'Prepare brief' }).click();
  await expect(page.getByRole('heading', { name: 'Site review' })).toBeVisible();
  await page.getByText('Read brief', { exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Review title' })).toBeVisible();
  await openPage(page, 'research');
  await page.getByLabel('Page URL').fill('https://example.org/');
  await page.getByLabel('Save to watchlist').check();
  await page.getByLabel('Watchlist name').fill('Weekly site audit');
  await page.getByRole('button', { name: 'Save watchlist item' }).click();
  await expect(page.getByRole('heading', { name: 'Weekly site audit' })).toBeVisible();
  await openPage(page, 'actions');
  await page.getByRole('button', { name: 'Update action' }).click();
  await page.getByRole('combobox', { name: 'Priority', exact: true }).selectOption('high');
  await page.getByLabel('Owner', { exact: true }).fill('Marketing');
  await page.getByRole('button', { name: 'Save action' }).click();
  await expect(page.getByText('Owner · Marketing')).toBeVisible();
  await openPage(page, 'research');
  await page.getByLabel('Page URL').fill('https://example.org/');
  await page.getByLabel('Schedule recurring research').check();
  await page.getByRole('button', { name: 'Create schedule' }).click();
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Resume', exact: true })).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByRole('heading', { name: 'Schedules', exact: true })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('schedules-mobile.png'), fullPage: true });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await disconnect(page);
  await expect(page.getByLabel('Workspace access key')).toBeVisible();
});
