// SPDX-License-Identifier: Apache-2.0
// The action plan of a project: what its research advised, what a person decided, and the later run that shows it done.
import type { Page } from '@playwright/test';
import { runIds } from '../stand-in/research.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const project = '/projects/harbor-cafe';
const phone = { width: 375, height: 812 };
/** Where the pictures of the screens go when a person asks for them. */
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;

async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png`, fullPage: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

const plan = (page: Page) => page.getByRole('region', { name: 'Recommended actions' });
const action = (page: Page, title: string) => plan(page).getByRole('listitem').filter({ has: page.getByRole('heading', { name: title }) });

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test.describe('the action plan', () => {
  test('shows urgent work first, with the findings behind it', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/actions`);
    await expect(plan(page).getByRole('heading', { level: 3 })).toHaveText([
      'Write a page about breakfast near the harbor',
      'Write a description for the menu page',
      'Say more in the title',
      'Describe the six images',
      'Add the opening hours to the home page',
    ]);
    const first = action(page, 'Write a page about breakfast near the harbor');
    await expect(first).toContainText('High priority');
    await expect(first).toContainText('Open');
    await inBothThemes(page, 'actions', testInfo.project.name);
    await plan(page).getByLabel('Status').selectOption('Dismissed');
    await expect(plan(page).getByRole('heading', { level: 3 })).toHaveText(['Describe the six images']);
    await plan(page).getByLabel('Status').selectOption('All statuses');
    await first.getByRole('link', { name: 'Evidence 5' }).click();
    await expect(page).toHaveURL(`${project}/runs/${runIds.keywords}#finding-5`);
    await expect(page.locator('#finding-5')).toContainText('vegan breakfast harbor');
  });

  test('keeps what a person decided', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/actions`);
    const title = 'Say more in the title';
    await page.getByRole('button', { name: `Update action: ${title}` }).click();
    const item = action(page, title);
    await item.getByLabel('Priority').selectOption('High');
    await item.getByLabel('Status').selectOption('In progress');
    await item.getByLabel('Owner').fill('Mia');
    await item.getByLabel('Work reference').fill('https://tracker.example.com/12');
    await inBothThemes(page, 'action-edited', testInfo.project.name);
    await item.getByRole('button', { name: 'Save action' }).click();
    await expect(item).toContainText('In progress');
    await expect(item).toContainText('Owner · Mia');
    await expect(item).toContainText('Work reference · https://tracker.example.com/12');
    await expect(item.getByRole('link', { name: 'tracker.example.com' })).toHaveAttribute('href', 'https://tracker.example.com/12');
    await plan(page).getByLabel('Status').selectOption('Implemented');
    await expect(plan(page).getByRole('heading', { name: 'No actions with this status' })).toBeVisible();
    await plan(page).getByLabel('Status').selectOption('In progress');
    await page.getByRole('button', { name: `Update action: ${title}` }).click();
    await page.getByRole('button', { name: `Cancel update: ${title}` }).click();
    await expect(item.getByRole('button', { name: 'Save action' })).toHaveCount(0);
  });

  test('is verified with a later run of the same measurement', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/actions`);
    const title = 'Add the opening hours to the home page';
    await page.getByRole('button', { name: `Update action: ${title}` }).click();
    const item = action(page, title);
    await item.getByLabel('Status').selectOption('Verified');
    const proof = item.getByLabel('Verification run');
    await expect(proof.getByRole('option')).toHaveCount(2);
    await expect(proof.getByRole('option').first()).toHaveText('Select a later completed measurement');
    await expect(item.getByRole('button', { name: 'Save action' })).toBeDisabled();
    await proof.selectOption(runIds.week);
    await inBothThemes(page, 'action-verified', testInfo.project.name);
    await item.getByRole('button', { name: 'Save action' }).click();
    await expect(item.getByRole('link', { name: 'Verification run' })).toHaveAttribute('href', `${project}/runs/${runIds.week}`);

    await page.getByRole('button', { name: 'Update action: Write a description for the menu page' }).click();
    const alone = action(page, 'Write a description for the menu page');
    await alone.getByLabel('Status').selectOption('Verified');
    await expect(alone).toContainText('No later completed run uses these research settings.');
    await expect(alone.getByRole('link', { name: 'Run again' })).toHaveAttribute('href', `${project}/research?run=${runIds.audit}`);
  });

  test('of a project without any says where actions come from, also on a phone', async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(phone);
    await openAs('key', '/projects/green-bikes/actions');
    await expect(page.getByRole('heading', { name: 'No recommendations yet' })).toBeVisible();
    await expect(page.getByText('Actions appear when completed research identifies an opportunity.')).toBeVisible();
    await inBothThemes(page, 'actions-empty-phone', testInfo.project.name);

    await page.goto(`${project}/actions`);
    await expect(action(page, 'Say more in the title')).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await inBothThemes(page, 'actions-phone', testInfo.project.name);
  });
});
