// SPDX-License-Identifier: Apache-2.0
import { readFile } from 'node:fs/promises';
import type { SocialReport } from '@ever-pinler/runtime-api-client/api';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const social = '/projects/harbor-cafe/site-data/social';

test('daily results show growth, compare brands and rank posts for one network', async ({ page, openAs }) => {
  await openAs('site-data', social);
  const comparison = page.getByRole('table', { name: 'Compare' });
  await expect(comparison).toContainText('X · harborcafe');
  await expect(comparison.getByRole('cell', { name: /^\+22$/ })).toHaveCount(2);
  await page.getByRole('combobox', { name: /^Group by/ }).selectOption('By brand');
  await expect(comparison).toContainText('Hill Coffee');
  await expect(page.getByRole('slider', { name: 'Followers by day' })).toBeVisible();
  await expect(page.getByRole('grid', { name: 'Posting calendar' })).toBeVisible();
  await page.getByRole('combobox', { name: /^Network/ }).selectOption('X');
  await expect(page).toHaveURL(/network=x/);
  const posts = page.getByRole('table', { name: 'Posts' });
  await expect(posts.locator('tbody tr')).toHaveCount(2);
  await expect(posts.locator('tbody tr').first()).toContainText('Today at the cafe');
  await page.getByRole('combobox', { name: /^Rank posts by/ }).selectOption('Most views');
  await expect(posts.locator('tbody tr').first()).toContainText('Winter coffee tasting');
  await noSeriousFinding(page);
  await page.getByRole('combobox', { name: /^Account/ }).selectOption('X · harborcafe');
  await page.getByRole('button', { name: 'Refresh now' }).click();
  await expect(page.getByText('Refresh requested')).toBeVisible();
  const file = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download JSON' }).click();
  expect((await file).suggestedFilename()).toBe('social-report.json');
});

test('one website match can be tracked for a competitor, edited and stopped', async ({ page, openAs }) => {
  await openAs('site-data', social);
  const dialog = page.getByRole('dialog');
  await page.getByRole('button', { name: 'Add account' }).click();
  await dialog.getByLabel('How to add').selectOption('Find on a website');
  await dialog.getByLabel('Website').fill('https://example.com');
  await dialog.getByRole('button', { name: 'Find accounts' }).click();
  await dialog.getByRole('checkbox', { name: /harborvideos/ }).check();
  await dialog.getByLabel('Who owns this account?').selectOption('Competitor');
  await dialog.getByLabel('Competitor name').fill('Bay Bakery');
  await dialog.getByRole('button', { name: 'Add account' }).click();
  await expect(page.getByRole('link', { name: 'YouTube · harborvideos' })).toBeVisible();
  await expect(page.getByText('Bay Bakery', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Edit account' }).click();
  await dialog.getByLabel('Competitor name').fill('Bay Bread');
  await dialog.getByRole('button', { name: 'Save account' }).click();
  await expect(page.getByText('Bay Bread', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Stop tracking' }).click();
  await dialog.getByRole('button', { name: 'Stop tracking' }).click();
  await expect(page.getByRole('table', { name: 'Compare' })).not.toContainText('harborvideos');
});

test('a phone shows the network prices and workspace limit before the first account', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('site-data', '/projects/green-bikes/site-data/social');
  for (const network of ['X', 'Instagram', 'TikTok', 'YouTube', 'Facebook', 'LinkedIn']) {
    await expect(page.getByText(network, { exact: true })).toBeVisible();
  }
  await expect(page.getByRole('link', { name: 'Connect Treg' })).toHaveAttribute('href', '/settings/modules#plugin-ever.social.treg');
  await page.getByLabel('Daily limit for this workspace (USD)').fill('0');
  await page.getByRole('button', { name: 'Save daily limit' }).click();
  await expect(page.getByText(/Collection is paused/)).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(375);
  await noSeriousFinding(page);
});

test('viewers can compare and export without controls for spending or editing', async ({ page, openAs }) => {
  await openAs('site-data-viewer', social);
  await expect(page.getByRole('table', { name: 'Compare' })).toBeVisible();
  await page.getByText('Networks and costs', { exact: false }).first().click();
  await expect(page.getByRole('button', { name: 'Save daily limit' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Add account' })).toHaveCount(0);
  await page.getByRole('table', { name: 'Compare' }).getByRole('button', { name: 'X · harborcafe' }).click();
  await expect(page.getByRole('link', { name: 'X · harborcafe' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Refresh now' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Posts CSV' })).toBeVisible();
  await page.getByRole('combobox', { name: /^Account/ }).selectOption('Instagram · hillcoffee');
  await expect(page.getByRole('region', { name: 'Social results' })).toContainText('Nothing to compare with yet');
});

test('a profile URL and an explicit network go to the server together', async ({ page, openAs }) => {
  await openAs('site-data', social);
  await page.getByRole('button', { name: 'Add account' }).click();
  const form = page.getByRole('dialog');
  await form.getByLabel('Network').selectOption('LinkedIn');
  await form.getByLabel('Handle or profile URL').fill('https://example.com/company/harbor');
  const saved = page.waitForRequest((request) => request.method() === 'POST' && request.url().endsWith('/site-data/social'));
  await form.getByRole('button', { name: 'Add account' }).click();
  expect((await saved).postDataJSON()).toEqual({ network: 'linkedin', handle: 'https://example.com/company/harbor' });
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page.getByText('Waiting for the first check')).toBeVisible();
  await expect(page.getByRole('region', { name: 'Social results' }).getByText('Not measured yet')).toHaveCount(6);
  await expect(page.getByText('No daily counts recorded in this period')).toBeVisible();
});

test('CSV files keep untrusted account names and post text from becoming formulas', async ({ page, openAs }) => {
  await page.route('**/site-data/social?**', async (route) => {
    const response = await route.fetch();
    const report: SocialReport = await response.json();
    for (const row of report.accounts) row.name = '+123';
    for (const post of report.posts) post.text = '=1+2';
    await route.fulfill({ response, json: report });
  });
  await openAs('site-data', social);
  for (const [label, expected] of [['Social accounts CSV', `"'+123"`], ['Posts CSV', `"'=1+2"`]] as const) {
    const file = page.waitForEvent('download');
    await page.getByRole('button', { name: label, exact: true }).click();
    expect(await readFile(await (await file).path(), 'utf8')).toContain(expected);
  }
});

test('a partial import retries only unsaved profiles and the owner can queue unread accounts', async ({ page, openAs }) => {
  const submitted: string[] = [];
  await page.route('**/api/v1/projects/*/site-data/social', async (route) => {
    const body: { handle: string } = route.request().postDataJSON();
    submitted.push(body.handle);
    if (submitted.length === 2) {
      await route.fulfill({ status: 409, json: { status: 409, code: 'social_account_limit', message: 'Check the account limit.' } });
      return;
    }
    await route.continue();
  });
  await openAs('site-data', social);
  const dialog = page.getByRole('dialog');
  await page.getByRole('button', { name: 'Add account' }).click();
  await dialog.getByLabel('How to add').selectOption('Find on a website');
  await dialog.getByRole('button', { name: 'Find accounts' }).click();
  await dialog.getByRole('checkbox', { name: /harborvideos/ }).check();
  await dialog.getByRole('checkbox', { name: /harborclips/ }).check();
  await dialog.getByRole('button', { name: /Add 2 accounts/ }).click();
  await expect(dialog.getByText(/^Already added 1/)).toBeVisible();
  await expect(dialog.getByRole('checkbox', { name: /harborvideos/ })).toBeDisabled();
  await dialog.getByRole('button', { name: 'Add account' }).click();
  await expect(dialog).toBeHidden();
  expect(submitted).toEqual(['harborvideos', 'harborclips', 'harborclips']);
  await page.getByText('Networks and costs', { exact: false }).first().click();
  await page.getByRole('button', { name: 'Check remaining accounts' }).click();
  await expect(page.getByText(/^2 accounts queued/)).toBeVisible();
});
