// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

test('the overview shows the main numbers with their change, and the trend day by day', async ({ page, openAs }) => {
  await openAs('key', '/projects/harbor-cafe/overview');
  const numbers = page.getByRole('region', { name: 'Main measurements' });
  await expect(numbers.getByText('Clicks', { exact: true })).toBeVisible();
  await expect(numbers.getByText(/on the 30 days before$/).first()).toBeVisible();
  const trend = page.getByRole('slider', { name: 'Clicks' });
  await expect(trend).toHaveAttribute('aria-valuetext', /^Dec 19, 2026\. Clicks \d+\. The 30 days before \d+$/);
  await trend.focus();
  await page.keyboard.press('Home');
  await expect(trend).toHaveAttribute('aria-valuetext', /^Nov 20, 2026\. /);
  await expect(page.getByText('Not measured').first()).toBeVisible();
  await expect(page.getByRole('slider', { name: 'Where the keywords stand' })).toBeVisible();
  await expect(page.getByText('northwind.test')).toBeVisible();
  // A company without a site stands under its name.
  await expect(page.getByText('Tailspin Tours')).toBeVisible();
  // The cards other features bring still stand below.
  await expect(page.getByText('A card of Harbor Cafe')).toBeVisible();
});

/** How many tiles stand on each row, from the top of each tile. */
async function rowsOfTiles(page: Page) {
  const tops = await page
    .getByRole('region', { name: 'Main measurements' })
    .locator(':scope > *')
    .evaluateAll((tiles) => tiles.map((tile) => Math.round(tile.getBoundingClientRect().top)));
  const rows = new Map<number, number>();
  for (const top of tops) rows.set(top, (rows.get(top) ?? 0) + 1);
  return [...rows.values()];
}

test('the four tiles stand in one row, or two by two, never three and one', async ({ page, openAs }) => {
  await openAs('key', '/projects/harbor-cafe/overview');
  await expect(page.getByRole('region', { name: 'Main measurements' }).getByText('Clicks', { exact: true })).toBeVisible();
  for (const width of [1440, 1200, 1100, 1000, 900, 375]) {
    await page.setViewportSize({ width, height: 900 });
    const rows = await rowsOfTiles(page);
    expect([[4], [2, 2]], `at ${width} px`).toContainEqual(rows);
  }
});

test('beside Ever SI the names of the companies stay clear of their numbers', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 1200, height: 900 });
  await openAs('key', '/projects/harbor-cafe/overview');
  await page.getByRole('navigation', { name: 'Project navigation' }).getByRole('button', { name: 'Ever SI', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Close Ever SI' })).toBeVisible();
  const boxOf = (name: string) => page.getByRole('heading', { name, exact: true }).boundingBox();
  await expect(async () => {
    const [keywords, companies] = [await boxOf('Where the keywords stand'), await boxOf('Who the answers name')];
    expect(companies?.y).toBeGreaterThan(keywords?.y ?? 0);
    expect(companies?.x).toBe(keywords?.x);
  }).toPass();
});

test('another period reads the numbers of that period', async ({ page, openAs }) => {
  await openAs('key', '/projects/harbor-cafe/overview');
  await page.getByLabel('Reporting period').selectOption('Last 7 days');
  await expect(page.getByText(/on the 7 days before$/).first()).toBeVisible();
  await expect(page.getByRole('slider', { name: 'Clicks' })).toHaveAttribute('aria-valuetext', /^Dec 19, 2026\./);
  await page.getByRole('button', { name: 'Show as table' }).first().click();
  await expect(page.getByRole('table', { name: 'Clicks' }).locator('tbody tr')).toHaveCount(7);
});

test('a project without measurements says so', async ({ page, openAs }) => {
  await openAs('key');
  const created = await page.request.post('/api/v1/projects', {
    data: { name: 'Corner Bakery', domain: 'corner-bakery.example.com', market: 'US', language: 'en' },
  });
  expect(created.status()).toBe(201);
  await page.goto('/projects/corner-bakery-example-com/overview');
  await expect(page.getByText('Nothing has been measured for this project yet.')).toBeVisible();
  await expect(page.getByText('Not measured yet').first()).toBeVisible();
});

test('a part nobody measures says so, and the others stand', async ({ page, openAs }) => {
  await openAs('key');
  const created = await page.request.post('/api/v1/projects', {
    data: { name: 'Only Answers', domain: 'answers-only.example.com', market: 'US', language: 'en' },
  });
  expect(created.status()).toBe(201);
  await page.goto('/projects/answers-only-example-com/overview');
  const numbers = page.getByRole('region', { name: 'Main measurements' });
  await expect(numbers.getByText(/on the 30 days before$/)).toHaveCount(1);
  await expect(numbers.getByText('Not measured yet')).toHaveCount(3);
  await expect(page.getByText('Nothing has been measured for this project yet.')).toHaveCount(0);
  // Those with the fewest mentions stand together, and the project stands on its own.
  await expect(page.getByText('answers-only.example.com').last()).toBeVisible();
  await expect(page.getByText('4 others')).toBeVisible();
  await page.goto('/portfolio');
  const line = page.getByRole('table', { name: 'All projects' }).getByRole('row', { name: /Only Answers/ });
  // Nobody measured its clicks, and that is not 0.
  await expect(line.getByRole('cell').nth(1)).toBeVisible();
  await expect(line.getByRole('cell').nth(1)).not.toHaveText(/\d/);
});

test('the portfolio lists every project, sorted and filtered in place', async ({ page, openAs }) => {
  await openAs('key', '/projects/harbor-cafe/overview');
  await page.getByRole('link', { name: 'All projects' }).click();
  await expect(page).toHaveURL('/portfolio');
  const table = page.getByRole('table', { name: 'All projects' });
  await expect(table.getByRole('link', { name: 'Harbor Cafe' })).toBeVisible();
  await table.getByRole('button', { name: 'Clicks' }).click();
  await expect(table.getByRole('columnheader', { name: /Clicks/ })).toHaveAttribute('aria-sort', 'descending');
  await page.getByRole('button', { name: 'Filter' }).click();
  await page.getByRole('searchbox', { name: 'Contains' }).first().fill('Green');
  await page.keyboard.press('Escape');
  await expect(table.locator('tbody th')).toHaveText(['Green Bikes']);
  await table.getByRole('link', { name: 'Green Bikes' }).click();
  await expect(page).toHaveURL('/projects/green-bikes/overview');
});

for (const scheme of ['light', 'dark'] as const) {
  test(`no accessibility finding on the overview and the portfolio in ${scheme}`, async ({ page, openAs }) => {
    test.slow();
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('key', '/projects/harbor-cafe/overview');
    await expect(page.getByRole('slider', { name: 'Where the keywords stand' })).toBeVisible();
    await noSeriousFinding(page);
    await openAs('key', '/portfolio');
    await expect(page.getByRole('table', { name: 'All projects' })).toBeVisible();
    await noSeriousFinding(page);
  });
}
