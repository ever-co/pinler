// SPDX-License-Identifier: Apache-2.0
// The providers page: the suppliers of research and every plugin a workspace keeps keys for, by what they are for, with
// the row of the code host that submissions draws, and the keys of each saved, checked and taken away.
import AxeBuilder from '@axe-core/playwright';
import type { Page } from '@playwright/test';
import { expect, test } from './browser.ts';
import { expectOpenPage } from './menu.ts';

const pictures = process.env.PINLER_PROVIDERS_SHOTS;

async function noSeriousFinding(page: Page) {
  const { violations } = await new AxeBuilder({ page }).analyze();
  const serious = violations.filter((violation) => violation.impact === 'serious' || violation.impact === 'critical');
  expect(serious.map((violation) => `${violation.id}: ${violation.nodes.map((node) => node.html).join(' ')}`)).toEqual([]);
}

/** Every text reaches its contrast in the light theme and in the dark one; the pictures show both. */
async function inBothThemes(page: Page, name: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${test.info().project.name}-${name}-${theme}.png`, fullPage: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test('the providers stand by what they are for, and the code host is the row of submissions', async ({ page, openAs }) => {
  await openAs('account', '/providers');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Providers');
  const groups = page.getByRole('heading', { level: 2 });
  await expect(groups).toHaveText(['Provider capabilities', 'Writing models', 'Search and visit data', 'Monthly allowance']);
  const research = page.getByRole('region', { name: 'Provider capabilities' });
  const keywords = research.locator('#provider-made-up-keywords');
  await expect(keywords.getByRole('heading', { level: 3 })).toHaveText('Made-up keywords');
  await expect(keywords).toContainText('Keyword research · Rank tracking');
  await expect(keywords.getByText('setup required')).toBeVisible();
  await expect(research.locator('#provider-made-up-audit').getByText('ready', { exact: true })).toBeVisible();
  await expect(page.locator('#provider-github').getByRole('heading', { name: 'GitHub', level: 3 })).toHaveCount(1);
  await expect(page.locator('#provider-github').getByText('Manage GitHub')).toBeVisible();
  await inBothThemes(page, 'list');
});

test('an owner saves a key that never comes back, checks it, and disconnects the provider', async ({ page, openAs }) => {
  await openAs('account', '/providers#provider-made-up-visits');
  const row = page.locator('#provider-made-up-visits');
  await expect(row).toBeFocused();
  await expect(row.getByText('Enabled for this workspace')).toBeVisible();
  const site = row.getByLabel('Site address');
  const key = row.getByLabel('API key');
  await expect(site).toHaveValue('https://harbor-cafe.example.com');
  await expect(key).toHaveValue('');
  await expect(row.getByText('Saved · enter a value to replace')).toBeVisible();
  await expect(row.getByText('Not checked since the keys were saved.')).toBeVisible();
  await inBothThemes(page, 'open');

  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(row.getByRole('status').filter({ hasText: 'No changed fields.' })).toBeVisible();
  await key.fill('made-up-key-wrong');
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(row.getByRole('status').filter({ hasText: 'Settings saved.' })).toBeVisible();
  await expect(key).toHaveValue('');
  await row.getByRole('button', { name: 'Check the keys' }).click();
  await expect(row.getByText('The service refused this API key. Copy it again from its settings.')).toBeVisible();
  await key.fill('made-up-key-2');
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(row.getByText('Not checked since the keys were saved.')).toBeVisible();
  await row.getByRole('button', { name: 'Check the keys' }).click();
  await expect(row.getByText('The service accepted these keys.')).toBeVisible();
  await noSeriousFinding(page);

  await row.getByRole('button', { name: 'Disconnect provider' }).click();
  await expect(row.getByText('Remove this workspace’s saved credentials and disable the provider?')).toBeVisible();
  await row.getByRole('button', { name: 'Cancel' }).click();
  await row.getByRole('button', { name: 'Disconnect provider' }).click();
  await row.getByRole('button', { name: 'Confirm disconnect' }).click();
  await expect(row.getByRole('status').filter({ hasText: 'Disconnected.' })).toBeVisible();
  await expect(row.getByText('Disabled for this workspace')).toBeVisible();
  await expect(row.getByText('disabled', { exact: true })).toBeVisible();
  await expect(site).toHaveValue('');
  await row.getByRole('button', { name: 'Enable provider' }).click();
  await expect(row.getByText('Enabled for this workspace')).toBeVisible();
  await expect(row.getByText('setup required')).toBeVisible();
});

test('a wrong value is refused with the sentence of the server, and a model of the operator says whose keys it uses', async ({ page, openAs }) => {
  await openAs('account', '/providers#provider-made-up-keywords');
  const row = page.locator('#provider-made-up-keywords');
  await row.getByLabel('Login').fill('a\u0001b');
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(row.getByRole('alert')).toHaveText('The credential changes contain an unsupported field or invalid value.');

  const writer = page.locator('#provider-made-up-writer');
  await writer.getByText('Manage Made-up writer').click();
  await expect(writer.getByText('Works with the keys of this installation until this workspace saves its own.')).toBeVisible();
  await expect(writer).toContainText('Writes articles for the content plan');
});

test('a provider with all its keys says what it still needs', async ({ page, openAs }) => {
  await openAs('account', '/providers#provider-made-up-keywords');
  const row = page.locator('#provider-made-up-keywords');
  const lack = row.getByText('Name a model that searches.');
  await expect(row.getByLabel('Login')).toBeVisible();
  await expect(lack).toHaveCount(0);
  await row.getByLabel('Login').fill('without-a-model');
  await row.getByLabel('API password').fill('made-up-key');
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(lack).toBeVisible();
  await expect(row.getByText('setup required')).toBeVisible();
  await inBothThemes(page, 'lack');

  await row.getByLabel('Login').fill('searcher');
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(lack).toHaveCount(0);
  await expect(row.getByText('ready', { exact: true })).toBeVisible();
});

test('a member who is no owner reads the settings of a provider and gets no way to change them', async ({ page, openAs }) => {
  await openAs('toolbox-member', '/providers#provider-made-up-visits');
  await expect(page.getByText('Only owners of the workspace connect services.')).toBeVisible();
  const row = page.locator('#provider-made-up-visits');
  await expect(row.getByText('Settings of Made-up visits')).toBeVisible();
  await expect(row.getByText('Enabled for this workspace')).toBeVisible();
  await expect(row.locator('dt', { hasText: 'Site address' }).locator('+ dd')).toHaveText('https://harbor-cafe.example.com');
  await expect(row.locator('input, button')).toHaveCount(0);
});

test('the page of a project is the same page, marked in the navigation of that project', async ({ page, openAs }) => {
  await openAs('account', '/projects/green-bikes/providers');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Providers');
  await expectOpenPage(page, 'providers');
  await expect(page.locator('#provider-made-up-visits')).toBeVisible();
});

test('the month of the workspace says what its runs reserved and what is left', async ({ page, openAs }) => {
  await openAs('account', '/providers');
  const month = page.getByRole('region', { name: 'Monthly allowance' });
  const figure = (label: string) => month.locator('dt', { hasText: label }).locator('xpath=following-sibling::dd[1]');
  await expect(figure('Metered runs · 2026-12 UTC')).toHaveText('15');
  await expect(figure('Reserved budget units')).toHaveText('42');
  await expect(figure('Monthly unit limit')).toHaveText('100');
  await expect(figure('Remaining budget units')).toHaveText('58');
  await month.scrollIntoViewIfNeeded();
  await inBothThemes(page, 'monthly-allowance');

  await page.setViewportSize({ width: 375, height: 812 });
  await figure('Remaining budget units').scrollIntoViewIfNeeded();
  await expect(figure('Remaining budget units')).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(375);
  await inBothThemes(page, 'monthly-allowance-phone');
});

test('a workspace without a limit has nothing left to count down', async ({ page, openAs }) => {
  await page.route('**/api/v1/usage', (route) => route.fulfill({ json: { month: '2026-12', meteredRuns: 0, reservedUnits: 0, limit: null, remaining: null } }));
  await openAs('account', '/providers');
  const month = page.getByRole('region', { name: 'Monthly allowance' });
  await expect(month.getByText('Uncapped')).toBeVisible();
  await expect(month.getByText('Remaining budget units')).toHaveCount(0);
});
