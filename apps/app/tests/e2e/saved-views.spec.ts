// SPDX-License-Identifier: Apache-2.0
// The saved views of a project: a report is saved with its filters, found again in the library, changed and put away.
import type { Page } from '@playwright/test';
import { viewIds } from '../stand-in/saved-views.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { openPage } from './menu.ts';

const phone = { width: 375, height: 812 };
/** Where the pictures of the screens go when a person asks for them. */
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;
const harbor = '/projects/harbor-cafe';
const bikes = '/projects/green-bikes';

async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png`, fullPage: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

const row = (page: Page, name: string) => page.getByRole('article').filter({ has: page.getByRole('heading', { name, exact: true }) });

/** Calls the API as the open page does. */
const call = (page: Page, method: string, path: string, body: unknown) =>
  page.evaluate(
    async ([verb, address, sent]) => {
      const headers = { 'content-type': 'application/json' };
      const answer = await fetch(`/api/v1${address}`, { method: verb, headers, body: JSON.stringify(sent) });
      return answer.status;
    },
    [method, path, body] as const,
  );

async function chooseWindows(page: Page, windows: Record<string, string>) {
  for (const [label, date] of Object.entries(windows)) await page.getByLabel(label, { exact: true }).fill(date);
  await page.getByRole('button', { name: 'Compare windows' }).click();
}

test('a comparison is saved, renamed and opened again with its windows', async ({ page, openAs }, testInfo) => {
  await openAs('key', `${bikes}/answer-cohorts`);
  await chooseWindows(page, { 'baseline from': '2025-01-01', 'baseline to': '2025-01-31', 'current from': '2025-02-01', 'current to': '2025-02-28' });
  await page.getByText('Save this view', { exact: true }).click();
  await page.getByLabel('View name', { exact: true }).fill('Spring citations');
  await page.getByRole('button', { name: 'Save view', exact: true }).dblclick();
  const open = page.getByRole('link', { name: 'Open saved report' });
  await expect(open).toBeVisible();
  const id = new URL((await open.getAttribute('href')) ?? '', 'http://localhost').searchParams.get('view') ?? '';
  await page.getByRole('link', { name: 'Manage saved views' }).click();
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(row(page, 'Spring citations')).toContainText('Baseline Jan 1, 2025 – Jan 31, 2025 · Current Feb 1, 2025 – Feb 28, 2025 (UTC)');

  // A name typed over a view somebody changed meanwhile is refused, and the list shows what is there now.
  await row(page, 'Spring citations').getByRole('button', { name: 'Rename' }).click();
  expect(await call(page, 'PATCH', `${bikes}/saved-views/${id}`, { revision: 1, name: 'Team revision' })).toBe(200);
  await expect(page.getByLabel('New view name')).toBeFocused();
  await page.getByLabel('New view name').fill('Stale change');
  await page.getByRole('button', { name: 'Save name' }).click();
  await expect(page.getByRole('alert')).toHaveText('This saved view changed. Reload it before saving.');
  await expect(row(page, 'Stale change')).toHaveCount(0);
  await row(page, 'Team revision').getByRole('button', { name: 'Rename' }).click();
  await page.getByLabel('New view name').fill('Spring brand citations');
  await page.getByRole('button', { name: 'Save name' }).click();
  await row(page, 'Spring brand citations').getByRole('link', { name: 'Open report' }).click();
  await expect(page.getByLabel('baseline from', { exact: true })).toHaveValue('2025-01-01');

  await chooseWindows(page, { 'current to': '2025-03-05' });
  await page.getByText('Saved view · Spring brand citations', { exact: true }).click();
  await inBothThemes(page, 'save-view', testInfo.project.name);
  await page.getByRole('button', { name: 'Update saved view' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Saved Spring brand citations' })).toBeVisible();
  await page.getByRole('link', { name: 'Manage saved views' }).click();
  await expect(row(page, 'Spring brand citations')).toContainText(/Mar 5, 2025/);
});

test('the history of the audits is saved with its days and both audits', async ({ page, openAs }) => {
  await openAs('key', `${harbor}/audit-history/history`);
  const audit = (start: string) => page.getByRole('table', { name: 'Audits of the project' }).locator('tbody tr', { hasText: start });
  await page.getByLabel('From', { exact: true }).fill('2026-12-05');
  await page.getByRole('button', { name: 'Apply dates' }).click();
  await audit('5eed0777').getByRole('button', { name: 'Use as baseline' }).click();
  await audit('5eed0bbb').getByRole('button', { name: 'Use as current' }).click();
  await page.getByText('Save this view', { exact: true }).click();
  await page.getByLabel('View name', { exact: true }).fill('Menu page revisions');
  await page.getByRole('button', { name: 'Save view', exact: true }).click();
  await page.getByRole('link', { name: 'Open saved report' }).click();
  await expect(page.getByText('Saved view · Menu page revisions', { exact: true })).toBeVisible();
  await openPage(page, 'saved-views');
  await expect(row(page, 'Menu page revisions')).toContainText('From Dec 5, 2026 (UTC) · Baseline selected · Current audit selected');
  await row(page, 'Menu page revisions').getByRole('link', { name: 'Open report' }).click();
  await expect(page.getByLabel('From', { exact: true })).toHaveValue('2026-12-05');
  await expect(page.getByRole('region', { name: 'Page findings' }).getByText('Newly reported').first()).toBeVisible();
  // Two audits that cannot be compared are no view to save.
  await audit('5eed0bbb').getByRole('button', { name: 'Use as baseline' }).click();
  await expect(page.getByText('Saved view · Menu page revisions', { exact: true })).toHaveCount(0);
});

test('a view is put away and comes back', async ({ page, openAs }, testInfo) => {
  await openAs('key', `${harbor}/saved-views`);
  await expect(page.getByRole('article')).toHaveCount(2);
  await inBothThemes(page, 'saved-views', testInfo.project.name);
  await row(page, 'December audits').getByRole('button', { name: 'Archive' }).click();
  await expect(row(page, 'December audits')).toHaveCount(0);
  await page.getByLabel('Show').selectOption('archived');
  await row(page, 'December audits').getByRole('button', { name: 'Restore' }).click();
  await expect(page.getByRole('heading', { name: 'No archived views' })).toBeVisible();
  await page.getByLabel('Show').selectOption('active');
  await expect(row(page, 'December audits')).toBeVisible();
});

test('a view whose audit is gone takes a new name, opens and asks for another audit', async ({ page, openAs }, testInfo) => {
  await openAs('key', `${harbor}/saved-views`);
  await expect(page.getByRole('article')).toHaveCount(2);
  // The stand-in keeps a view of an audit it does not have, as a view is once its audit is gone.
  const filters = { from: '2026-12-05', baselineId: '5eed0fff-0000-4000-8000-000000000099', currentId: '5eed0bbb-0000-4000-8000-000000000011' };
  expect(await call(page, 'POST', `${harbor}/saved-views`, { name: 'Autumn audits', report: 'audit-history', filters })).toBe(201);
  await page.reload();
  await row(page, 'Autumn audits').getByRole('button', { name: 'Rename' }).click();
  await page.getByLabel('New view name').fill('Before the new menu');
  await page.getByRole('button', { name: 'Save name' }).click();
  await row(page, 'Before the new menu').getByRole('link', { name: 'Open report' }).click();
  await expect(page.getByText('Saved view · Before the new menu', { exact: true })).toBeVisible();
  const gone = page.getByRole('status').filter({ hasText: 'The audit of this view is gone. Choose another one.' });
  await expect(gone).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await inBothThemes(page, 'gone-audit', testInfo.project.name);
  const audits = page.getByRole('table', { name: 'Audits of the project' });
  await audits.locator('tbody tr', { hasText: '5eed0777' }).getByRole('button', { name: 'Use as baseline' }).click();
  await expect(gone).toHaveCount(0);
  await page.getByText('Saved view · Before the new menu', { exact: true }).click();
  await page.getByRole('button', { name: 'Update saved view' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Saved Before the new menu' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Page findings' }).getByText('Newly reported').first()).toBeVisible();
});

test('the addresses of the old app open the saved report, and other projects do not see it', async ({ page, openAs }) => {
  await openAs('key', `${harbor}/audit-history?view=${viewIds.december}`);
  await expect(page).toHaveURL(new RegExp(`/audit-history/history\\?view=${viewIds.december}`));
  await expect(page.getByLabel('From', { exact: true })).toHaveValue('2026-12-05');
  await page.goto(`${harbor}/answer-cohorts?view=${viewIds.december}`);
  await expect(page.getByRole('heading', { name: 'This view belongs to another report' })).toBeVisible();
  await page.getByRole('link', { name: 'Open the saved report' }).click();
  await expect(page.getByText('Saved view · December audits', { exact: true })).toBeVisible();
  await page.goto(`${bikes}/answer-cohorts?view=${viewIds.winter}`);
  await expect(page.getByRole('alert')).toHaveText('Saved view unavailable.');
  await expect(page.getByText('Winter citations')).toHaveCount(0);
  await page.getByRole('link', { name: 'Back to saved views' }).click();
  await expect(page.getByRole('heading', { name: 'No saved views yet' })).toBeVisible();
});

test('a list that fails can be read again', async ({ page, openAs }) => {
  let isDown = true;
  await page.route('**/api/v1/projects/*/saved-views?*', (route) => {
    if (!isDown) return route.continue();
    return route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message: 'Service temporarily unavailable' } });
  });
  await openAs('key', `${harbor}/saved-views`);
  await expect(page.getByRole('alert')).toHaveText('Service temporarily unavailable');
  isDown = false;
  await page.getByRole('button', { name: 'Retry saved views' }).click();
  await expect(page.getByRole('article')).toHaveCount(2);
});

test('the days of the address win over those of the view it names', async ({ page, openAs }) => {
  const days = 'baselineFrom=2025-01-01&baselineTo=2025-01-05&currentFrom=2025-01-06&currentTo=2025-01-08';
  await openAs('key', `${harbor}/answer-cohorts?view=${viewIds.winter}&${days}`);
  await expect(page.getByText('Saved view · Winter citations', { exact: true })).toBeVisible();
  await expect(page.getByLabel('current to', { exact: true })).toHaveValue('2025-01-08');
});

test('more views than a page holds are read page by page, on a phone too', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize(phone);
  await openAs('key', `${harbor}/saved-views`);
  await expect(page.getByRole('article')).toHaveCount(2);
  await inBothThemes(page, 'phone-saved-views', testInfo.project.name);
  for (let place = 1; place <= 10; place++) {
    const view = { name: `Archive series ${place}`, report: 'audit-history', filters: {} };
    expect(await call(page, 'POST', `${harbor}/saved-views`, view)).toBe(201);
  }
  await page.reload();
  await expect(page.getByRole('article')).toHaveCount(10);
  await page.getByRole('button', { name: 'Next views' }).click();
  await expect(row(page, 'Winter citations')).toBeVisible();
  await expect(page.getByText('Page 2', { exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(phone.width);
});
