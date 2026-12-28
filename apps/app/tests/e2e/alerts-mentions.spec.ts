// SPDX-License-Identifier: Apache-2.0
// What the mentions tell on the Alerts page: a mention that came or went, a reply only the person can answer, and a
// draft that waits to be read. Its video shows the way from an alert to the mentions.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const alerts = '/projects/harbor-cafe/alerts';
const mentions = '/projects/harbor-cafe/mentions';
/** Where the pictures of the screen go when a person asks for them. */
const pictures = process.env.PINLER_ALERT_SCREENSHOTS;

/** Each alert, newest first: what it says, and what saw it. */
const told = [
  ['A page no longer mentions this product', 'Placement check'],
  ['A page now mentions this product', 'Placement check'],
  ['A reply needs you', 'Outreach reply'],
  ['A draft is ready to read', 'Pitch draft'],
] as const;

/** Each condition a rule can wait for, with the line that explains it. */
const conditions = [
  ['Reply needs you', 'Raised when an agent records a reply that asks for money, a paid placement, a link back or a guest post.'],
  ['Draft ready', 'Raised when an agent or Pinler writes a draft someone else wrote last, once per hand-over.'],
  ['Mention live', "Raised when Pinler's daily read of an agreed thread's page finds the product named there."],
  ['Mention removed', "Raised when Pinler's daily read of a live mention's page finds the product gone."],
] as const;

/** Every text reaches its contrast in the light theme and in the dark one; the pictures show both. */
async function inBothThemes(page: Page, name: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${name}-${theme}.png`, fullPage: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test('each alert of the mentions says what happened and leads to them', async ({ page, openAs }, testInfo) => {
  await openAs('alerts-mentions', alerts);
  const entries = page.getByRole('region', { name: 'Newest alerts' }).getByRole('listitem');
  await expect(entries).toHaveCount(told.length);
  for (const [index, [headline, source]] of told.entries()) {
    const entry = entries.nth(index);
    await expect(entry).toContainText(headline);
    await expect(entry).toContainText(source);
    await expect(entry.getByRole('link', { name: 'Mentions' })).toHaveAttribute('href', mentions);
  }
  await inBothThemes(page, `${testInfo.project.name}-mentions`);

  await entries.nth(2).getByRole('button', { name: 'Mark read' }).click();
  await expect(entries.nth(2).getByRole('button', { name: 'Mark read' })).toHaveCount(0);
  await entries.nth(2).getByRole('link', { name: 'Mentions' }).click();
  await expect(page).toHaveURL(mentions);
  await expect(page.getByRole('heading', { level: 1, name: 'Mentions' })).toBeVisible();
});

test('a rule waits for each thing the mentions tell', async ({ page, openAs }) => {
  await openAs('alerts-mentions', alerts);
  const rules = page.getByRole('region', { name: 'Alert rules' });
  for (const [condition, note] of conditions) {
    await rules.getByLabel('Alert condition').selectOption(condition);
    await expect(rules.getByText(note)).toBeVisible();
    await rules.getByRole('button', { name: 'Enable rule' }).click();
    await expect(rules.getByRole('listitem').filter({ hasText: condition })).toContainText('Enabled');
  }
  await expect(rules.getByRole('listitem')).toHaveCount(conditions.length);
});

test('the alerts of the mentions fit a phone', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('alerts-mentions', alerts);
  await expect(page.getByRole('region', { name: 'Newest alerts' }).getByRole('listitem')).toHaveCount(told.length);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await inBothThemes(page, `${testInfo.project.name}-mentions-phone`);
});
