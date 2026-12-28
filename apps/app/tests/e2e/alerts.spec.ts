// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const alerts = '/projects/harbor-cafe/alerts';
/** Where the pictures of the screen go when a person asks for them. */
const pictures = process.env.PINLER_ALERT_SCREENSHOTS;

async function picture(page: Page, name: string, engine: string) {
  if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}.png`, fullPage: true });
}

/** Every text reaches its contrast in the light theme and in the dark one; the pictures show both. */
async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    await picture(page, `${name}-${theme}`, engine);
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test('the inbox shows each alert with where it came from, and an alert is read once', async ({ page, openAs }, testInfo) => {
  await openAs('key', alerts);
  const inbox = page.getByRole('region', { name: 'Newest alerts' });
  const entries = inbox.getByRole('listitem');
  await expect(entries).toHaveCount(4);
  await expect(entries.nth(0)).toContainText('Clicks from search fell');
  await expect(entries.nth(0)).toContainText('Search performance');
  await expect(entries.nth(1)).toContainText('A destination no longer lists this product');
  await expect(entries.nth(1).getByRole('link', { name: 'Submissions' })).toHaveAttribute('href', '/projects/harbor-cafe/submissions');
  await expect(entries.nth(2).getByRole('link', { name: 'Indexing' })).toHaveAttribute('href', '/projects/harbor-cafe/site-data/indexing');
  await expect(inbox.getByText('Unread', { exact: true })).toHaveCount(3);
  await expect(inbox.getByRole('button', { name: 'Retry delivery' })).toHaveCount(0);
  await inBothThemes(page, 'inbox', testInfo.project.name);

  await entries.nth(0).getByRole('button', { name: 'Mark read' }).click();
  await expect(inbox.getByText('Unread', { exact: true })).toHaveCount(2);
  await expect(entries.nth(0).getByRole('button', { name: 'Mark read' })).toHaveCount(0);
});

test('the week of the answers stands in the inbox with its figures and leads to them', async ({ page, openAs }, testInfo) => {
  await openAs('visibility-team', alerts);
  const inbox = page.getByRole('region', { name: 'Newest alerts' });
  const week = inbox.locator('li').filter({ hasText: 'Your week in the answers of the engines' }).first();
  await expect(week.getByRole('listitem')).toHaveCount(7);
  await expect(week.getByRole('listitem').nth(1)).toHaveText('Visibility: 55% in 330 answers, 48% the week before (a clear change).');
  await expect(week.getByRole('link', { name: 'Visibility' })).toHaveAttribute('href', '/projects/harbor-cafe/visibility');
  await inBothThemes(page, 'week', testInfo.project.name);
  await page.setViewportSize({ width: 375, height: 812 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(375);
  await inBothThemes(page, 'week-phone', testInfo.project.name);
});

test('a rule is enabled once, then paused and resumed', async ({ page, openAs }, testInfo) => {
  await openAs('key', alerts);
  const rules = page.getByRole('region', { name: 'Alert rules' });
  await expect(rules.getByLabel('Deliver to')).toHaveValue('inbox');
  await rules.getByLabel('Alert condition').selectOption('Listing removed');
  await expect(rules.getByText('Raised when a listing check finds a listed product gone from its destination.')).toBeVisible();
  await rules.getByRole('button', { name: 'Enable rule' }).click();
  await expect(rules.getByRole('button', { name: 'Rule enabled' })).toBeDisabled();
  const rule = rules.getByRole('listitem').filter({ hasText: 'Listing removed' });
  await expect(rule).toContainText('Newest alerts');
  await expect(rule).toContainText('Enabled');
  await inBothThemes(page, 'rules', testInfo.project.name);

  await rule.getByRole('button', { name: 'Pause' }).click();
  await expect(rule).toContainText('Paused');
  await expect(rules.getByRole('button', { name: 'Enable rule' })).toBeEnabled();
  await rules.getByRole('button', { name: 'Enable rule' }).click();
  await expect(rule).toContainText('Enabled');
  await expect(rules.getByRole('listitem')).toHaveCount(1);
});

test('an alert of a run says what moved, and leads to the run and to the one before it', async ({ page, openAs }, testInfo) => {
  await openAs('alerts-runs', alerts);
  const entries = page.getByRole('region', { name: 'Newest alerts' }).getByRole('listitem');
  await expect(entries).toHaveCount(2);
  await expect(entries.nth(0)).toContainText('Organic rank moved from 7 to 3');
  await expect(entries.nth(0)).toContainText('dataforseo · rank · Manual');
  await expect(entries.nth(0).getByRole('link', { name: 'Run evidence' })).toHaveAttribute('href', /^\/projects\/harbor-cafe\/runs\/[0-9a-f-]{36}$/);
  await expect(entries.nth(0).getByRole('link', { name: 'Previous run' })).toHaveAttribute('href', /^\/projects\/harbor-cafe\/runs\/[0-9a-f-]{36}$/);
  await expect(entries.nth(1)).toContainText('Research check failed');
  await expect(entries.nth(1)).toContainText('dataforseo · rank · Scheduled');
  await expect(entries.nth(1).getByRole('link', { name: 'Previous run' })).toHaveCount(0);
  await inBothThemes(page, 'runs', testInfo.project.name);

  const rules = page.getByRole('region', { name: 'Alert rules' });
  await expect(rules.getByLabel('Alert condition')).toHaveValue('run-failed');
  await rules.getByRole('button', { name: 'Enable rule' }).click();
  await expect(rules.getByRole('listitem').filter({ hasText: 'Failed check' })).toContainText('Enabled');
  await rules.getByLabel('Alert condition').selectOption('Organic rank change');
  await expect(rules.getByText('A change requires two distinct, dated numeric positions in the same search context.')).toBeVisible();
});

test('a long inbox comes by pages of 20', async ({ page, openAs }) => {
  await openAs('alerts-many', alerts);
  const inbox = page.getByRole('region', { name: 'Newest alerts' });
  await expect(inbox.getByRole('listitem')).toHaveCount(20);
  const pages = inbox.getByRole('navigation', { name: 'Pages of alerts' });
  await expect(pages.getByRole('button', { name: 'Previous' })).toBeDisabled();
  await pages.getByRole('button', { name: 'Next' }).click();
  await expect(inbox.getByRole('listitem')).toHaveCount(7);
  await expect(pages.getByRole('button', { name: 'Next' })).toBeDisabled();
  await pages.getByRole('button', { name: 'Previous' }).click();
  await expect(inbox.getByRole('listitem')).toHaveCount(20);
});

test('a project without alerts says so, also on a phone', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('key', '/projects/green-bikes/alerts');
  await expect(page.getByRole('region', { name: 'Newest alerts' }).getByText('No alerts yet.')).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await inBothThemes(page, 'empty-phone', testInfo.project.name);
});

test('the inbox and the rules fit a phone', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('key', alerts);
  await expect(page.getByRole('region', { name: 'Newest alerts' }).getByRole('listitem')).toHaveCount(4);
  await expect(page.getByRole('region', { name: 'Alert rules' }).getByRole('button', { name: 'Enable rule' })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await inBothThemes(page, 'phone', testInfo.project.name);
});

test('the overview of a project shows its newest alerts, with where each came from and when, and leads to all of them', async ({ page, openAs }, testInfo) => {
  await openAs('key', '/projects/harbor-cafe/overview');
  const recent = page.getByRole('region', { name: 'Newest alerts' });
  const entries = recent.getByRole('listitem');
  await expect(entries).toHaveCount(4);
  await expect(entries.nth(0)).toContainText('Clicks from search fell');
  await expect(entries.nth(0)).toContainText('Search performance');
  await expect(entries.nth(0).locator('time')).toHaveAttribute('datetime', /^2026-/);
  await inBothThemes(page, 'overview', testInfo.project.name);
  await recent.getByRole('link', { name: 'All alerts' }).click();
  await expect(page).toHaveURL(alerts);
});
