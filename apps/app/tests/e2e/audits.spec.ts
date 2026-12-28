// SPDX-License-Identifier: Apache-2.0
import type { Locator, Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const summary = '/projects/harbor-cafe/audit-history';

// The row as it was while the feature drew it: its names, where they lead and their order. The first page was called
// Summary in the row, and a page of the site marked none.
const tabs = [
  ['Health', summary],
  ['Issues', `${summary}/issues`],
  ['Pages', `${summary}/pages`],
  ['History', `${summary}/history`],
] as const;

const rowOf = (page: Page) => {
  const row = page.getByRole('main').getByRole('navigation').filter({ hasText: 'History' });
  return { row, links: row.getByRole('link'), open: row.locator('[aria-current="page"]') };
};

test('one row leads to the four pages and marks the open one', async ({ page, openAs }) => {
  await openAs('key', summary);
  const { row, links, open } = rowOf(page);
  for (const [name, address] of tabs) {
    await row.getByRole('link', { name, exact: true }).click();
    await expect(page).toHaveURL(address);
    await expect(open).toHaveText([name]);
    await expect(links).toHaveText(tabs.map(([label]) => label));
    for (const [place, [, href]] of tabs.entries()) await expect(links.nth(place)).toHaveAttribute('href', href);
  }

  await page.goto(`${summary}/pages/18`);
  await expect(open).toHaveText(['Pages']);
  await page.goto(`${summary}/campaign/5eed0ccc-0000-4000-8000-000000000012`);
  await expect(open).toHaveText(['History']);
  await page.goto(`${summary}/new`);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('New crawl');
  await expect(row).toHaveCount(0);
});

test('the row takes a chosen crawl along and drops it on the history', async ({ page, openAs }) => {
  await openAs('key', summary);
  const { row, links, open } = rowOf(page);
  await page.locator('main a[href*="/issues?crawl="]').first().click();
  await expect(page).toHaveURL(/issues[?]crawl=/);
  const { search } = new URL(page.url());
  for (const name of ['Issues', 'Pages', 'Health']) {
    await row.getByRole('link', { name, exact: true }).click();
    await expect(open).toHaveText([name]);
    for (const [place, [, address]] of tabs.entries()) {
      await expect(links.nth(place)).toHaveAttribute('href', place === 3 ? address : `${address}${search}`);
    }
  }
});

test('the summary shows the health of the last crawl, its trend by day and the issues by group', async ({ page, openAs }) => {
  await openAs('key', summary);
  const numbers = page.getByRole('region', { name: 'The last crawl' });
  await expect(numbers.getByText('Health', { exact: true })).toBeVisible();
  await expect(numbers.getByText('86', { exact: true })).toBeVisible();
  await expect(numbers.getByText(/on the crawl before$/).first()).toBeVisible();
  await expect(page.getByText(/^Crawl of Dec 19, 2026/)).toBeVisible();
  const trend = page.getByRole('slider', { name: 'Health by crawl' });
  await expect(trend).toHaveAttribute('aria-valuetext', /^Dec 19, 2026\. Health 86$/);
  await trend.focus();
  await page.keyboard.press('Home');
  await expect(trend).toHaveAttribute('aria-valuetext', /^Nov 21, 2026\. Health 71$/);
  await page.getByText('How the health is counted').click();
  await expect(page.getByText(/^Every HTML page the crawl read counts 1/)).toBeVisible();
  await page.getByRole('link', { name: /^Links/ }).click();
  await expect(page).toHaveURL(`${summary}/issues?group=links`);
});

test('the overview of a project shows the health of its last crawl and leads to the audit', async ({ page, openAs }) => {
  await openAs('key', '/projects/harbor-cafe/overview');
  const card = page.getByRole('region', { name: 'Site audit' });
  await expect(card.getByText('86', { exact: true })).toBeVisible();
  await expect(card.getByText('Errors', { exact: true })).toBeVisible();
  await expect(card.getByText(/on the crawl before$/).first()).toBeVisible();
  await card.getByRole('link', { name: 'Open the audit' }).click();
  await expect(page).toHaveURL(summary);
});

test('the issues of a group come errors first, each with how to fix it and a task for an agent', async ({ page, openAs }) => {
  await openAs('key', `${summary}/issues?group=links`);
  const table = page.getByRole('table', { name: 'Issues of the crawl' });
  await expect(table.locator('tbody tr')).toHaveCount(14);
  await expect(table.locator('tbody tr').first()).toContainText('A link leads to a page that does not work.');
  await table.getByRole('button', { name: 'A link leads to a page that does not work.' }).first().click();
  const fix = page.getByRole('dialog', { name: 'A link leads to a page that does not work.' });
  await expect(fix.getByText('Visitors land on an error, and crawlers waste their time.', { exact: true })).toBeVisible();
  await expect(fix.getByText('Point the link at a page that works, or bring the page back.', { exact: true })).toBeVisible();
  await expect(fix.locator('pre')).toContainText('Fix this problem of the page');
  await fix.getByRole('button', { name: 'Close' }).click();
  await page.getByLabel('Severity').selectOption('Warning');
  await expect(table.locator('tbody tr')).toHaveCount(2);
  await expect(page).toHaveURL(/severity=warning/);
  await page.getByLabel('Group').selectOption('Every group');
  await page.getByLabel('Severity').selectOption('Every severity');
  await page.getByLabel('Change').selectOption('Fixed');
  await expect(table.locator('tbody tr')).toHaveCount(2);
  await expect(table).toContainText('The redirects lead back to where they started.');
});

test('the pages table asks the server to search, filter and sort, and opens one page with its links', async ({ page, openAs }) => {
  await openAs('key', `${summary}/pages`);
  const table = page.getByRole('table', { name: 'Pages of the crawl' });
  await expect(table.locator('tbody tr')).toHaveCount(50);
  await page.getByRole('searchbox', { name: 'Search' }).fill('oyster');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/search=oyster/);
  await expect(table.locator('tbody th').filter({ hasText: 'oyster' })).not.toHaveCount(0);
  await expect(table.locator('tbody th').filter({ hasNotText: 'oyster' })).toHaveCount(0);
  await page.getByRole('searchbox', { name: 'Search' }).fill('');
  await page.keyboard.press('Enter');
  await page.getByLabel('Outcome').selectOption('Error answer');
  await expect(table.locator('tbody tr')).toHaveCount(3);
  await page.getByLabel('Order').selectOption('Slowest first');
  await table.getByRole('link', { name: 'menu/brunch-old' }).click();
  await expect(page).toHaveURL(`${summary}/pages/18`);
  await expect(page.getByRole('heading', { name: 'No title' })).toBeVisible();
  await expect(page.getByText('The page answers with a client error.')).toBeVisible();
  await expect(page.getByRole('table', { name: 'Links on this page' })).toBeVisible();
  await expect(page.getByRole('table', { name: 'Pages that link here' }).locator('tbody tr')).toHaveCount(2);
  await page.getByRole('link', { name: 'How to fix' }).click();
  await expect(page.getByText('Only the page /menu/brunch-old')).toBeVisible();
  await expect(page.getByRole('table', { name: 'Issues of the crawl' }).locator('tbody tr')).toHaveCount(1);
});

test('a page shows the pages that could link to it and those it could link to, with the words they share', async ({ page, openAs }) => {
  const lonely = '/blog/brunch-coffee-65';
  const shared = 'brunch, coffee';
  await openAs('key', `${summary}/pages/54`);
  const ideas = page.getByRole('region', { name: 'Link ideas' });
  const here = ideas.getByRole('table', { name: 'Pages that could link here' });
  await expect(here.locator('tbody tr')).toHaveCount(5);
  await expect(here.locator('tbody tr').first()).toContainText(shared);
  const linkTo = ideas.getByRole('table', { name: 'Pages it could link to' });
  await expect(linkTo.locator('tbody tr')).toHaveCount(2);
  await linkTo.getByRole('link', { name: lonely }).click();
  await expect(page).toHaveURL(/search=/);
  const table = page.getByRole('table', { name: 'Pages of the crawl' });
  await expect(table.locator('tbody tr')).toHaveCount(1);
  await openAs('key', `${summary}/pages/18`);
  await expect(page.getByText('The crawl found no link ideas for this page.')).toBeVisible();
});

test('a crawl starts within the limits of the server, and can be paused and stopped', async ({ page, openAs }) => {
  await openAs('key', summary);
  await page.getByRole('link', { name: 'New crawl' }).click();
  await expect(page).toHaveURL(`${summary}/new`);
  const most = page.getByLabel('Most pages');
  await expect(page.getByText('From 1 to 10,000')).toBeVisible();
  await most.fill('20000');
  expect(await most.evaluate((field: HTMLInputElement) => field.checkValidity())).toBe(false);
  const include = page.getByLabel('Only addresses that fit');
  await include.fill(Array.from({ length: 21 }, (_, line) => `/blog/${line}*`).join('\n'));
  expect(await include.evaluate((field: HTMLTextAreaElement) => field.checkValidity())).toBe(false);
  await include.fill('/blog/*');
  await most.fill('100');
  await page.getByRole('button', { name: 'Start a crawl' }).click();
  await expect(page).toHaveURL(summary);
  const running = page.getByRole('region', { name: 'Crawling https://harbor-cafe.example.com/' });
  await expect(running.getByText(/of at most 100 pages read$/)).toBeVisible();
  await running.getByRole('button', { name: 'Pause' }).click();
  await expect(running.getByText('Paused')).toBeVisible();
  await running.getByRole('button', { name: 'Resume' }).click();
  await expect(running.getByRole('button', { name: 'Pause' })).toBeVisible();
  await running.getByRole('button', { name: 'Stop' }).click();
  await expect(running).toBeHidden();
  await expect(page.getByRole('link', { name: 'New crawl' })).toBeVisible();
});

test('a site that was never crawled offers to start a crawl', async ({ page, openAs }) => {
  await openAs('key', '/projects/green-bikes/audit-history');
  await expect(page.getByRole('heading', { name: 'This site has not been crawled yet' })).toBeVisible();
  await page.getByRole('link', { name: 'Start a crawl' }).click();
  await expect(page).toHaveURL('/projects/green-bikes/audit-history/new');
  await expect(page.getByLabel('Start address')).toHaveAttribute('placeholder', 'https://green-bikes.example.com/');
});

test('the history lists the audits by date and compares two of the same scope, address by address', async ({ page, openAs }) => {
  await openAs('key', `${summary}/history`);
  const table = page.getByRole('table', { name: 'Audits of the project' });
  const row = (id: string) => table.locator('tbody tr', { hasText: id });
  await expect(table.locator('tbody tr')).toHaveCount(10);
  await expect(table.locator('tbody tr').first()).toContainText('5eed0ccc');
  await page.getByLabel('From', { exact: true }).fill('2026-12-05');
  await page.getByLabel('To', { exact: true }).fill('2026-12-01');
  await page.getByRole('button', { name: 'Apply dates' }).click();
  await expect(page.getByText('The end date must follow or equal the start date.')).toBeVisible();
  await page.getByLabel('To', { exact: true }).fill('2026-12-19');
  await page.getByRole('button', { name: 'Apply dates' }).click();
  await expect(page).toHaveURL(/from=2026-12-05/);
  await expect(table.locator('tbody tr')).toHaveCount(6);
  await row('5eed0777').getByRole('button', { name: 'Use as baseline' }).click();
  await row('5eed0ccc').getByRole('button', { name: 'Use as current' }).click();
  await expect(row('5eed0777').getByRole('button', { name: 'Use as baseline' })).toHaveAttribute('aria-pressed', 'true');
  const findings = page.getByRole('region', { name: 'Page findings' });
  await expect(findings.getByText('Newly reported').first()).toBeVisible();
  await expect(findings.getByText('Reported in both').first()).toBeVisible();
  await expect(findings.getByText(/^1 to 10 of \d+ pages$/)).toBeVisible();
  await findings.getByRole('button', { name: 'Next pages' }).click();
  await expect(findings.getByText(/^11 to 20 of \d+ pages$/)).toBeVisible();
  await row('5eed0ccc').getByRole('button', { name: 'Use as baseline' }).click();
  await expect(page.getByText('Select a baseline earlier than the current audit.')).toBeVisible();
  await expect(findings).toHaveCount(0);
});

test('the campaign of an audit counts each audit of its scope against the one before', async ({ page, openAs }) => {
  await openAs('key', `${summary}/history`);
  await page
    .getByRole('table', { name: 'Audits of the project' })
    .locator('tbody tr', { hasText: '5eed0ccc' })
    .getByRole('link', { name: 'View audit trend' })
    .click();
  await expect(page).toHaveURL(`${summary}/campaign/5eed0ccc-0000-4000-8000-000000000012`);
  const table = page.getByRole('table', { name: 'Audits in this trend' });
  await expect(table.locator('tbody tr')).toHaveCount(10);
  await table.locator('tbody tr').first().getByRole('button', { name: 'Compare findings' }).click();
  const chosen = page.getByRole('region', { name: 'Selected comparison' });
  await expect(chosen).toContainText('5eed0bbb');
  await expect(chosen).toContainText('5eed0ccc');
  await expect(page.getByRole('region', { name: 'Page findings' }).getByText('Reported in both').first()).toBeVisible();
  await page.getByRole('button', { name: 'Next', exact: true }).click();
  await expect(table.locator('tbody tr')).toHaveCount(1);
  await expect(table).toContainText('No earlier completed audit in this period');
  await expect(table).not.toContainText('5eed0111');
  await page.getByRole('link', { name: 'Back to audit history' }).click();
  await expect(page).toHaveURL(`${summary}/history`);
});

for (const scheme of ['light', 'dark'] as const) {
  test(`no accessibility finding on the pages of the audit in ${scheme}`, async ({ page, openAs }) => {
    test.slow();
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('key', summary);
    await expect(page.getByRole('slider', { name: 'Health by crawl' })).toBeVisible();
    await noSeriousFinding(page);
    await openAs('key', `${summary}/issues`);
    await page.getByRole('button', { name: 'The page answers with a client error.' }).first().click();
    await expect(page.getByRole('dialog').locator('pre')).toBeVisible();
    await noSeriousFinding(page);
    await openAs('key', `${summary}/pages/18`);
    await expect(page.getByRole('table', { name: 'Links on this page' })).toBeVisible();
    await noSeriousFinding(page);
    await openAs('key', `${summary}/pages/54`);
    await expect(page.getByRole('table', { name: 'Pages it could link to' })).toBeVisible();
    await noSeriousFinding(page);
    await openAs('key', `${summary}/new`);
    await expect(page.getByLabel('Most pages')).toBeVisible();
    await noSeriousFinding(page);
    await openAs('key', `${summary}/history?baseline=5eed0666-0000-4000-8000-000000000006&current=5eed0ccc-0000-4000-8000-000000000012`);
    await expect(page.getByRole('region', { name: 'Page findings' }).getByText('Newly reported').first()).toBeVisible();
    await noSeriousFinding(page);
    await openAs('key', `${summary}/campaign/5eed0ccc-0000-4000-8000-000000000012`);
    await expect(page.getByRole('table', { name: 'Audits in this trend' })).toBeVisible();
    await noSeriousFinding(page);
  });
}

const placeOf = (part: Locator) =>
  part.evaluate((element) => {
    const { top, bottom, right } = element.getBoundingClientRect();
    return { middle: (top + bottom) / 2, right };
  });

test('on a phone the order of a list stands on the line of its buttons', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('key', `${summary}/history`);
  const columns = await placeOf(page.getByRole('button', { name: /^Columns/ }));
  const order = await placeOf(page.getByRole('combobox', { name: 'Sort by' }));
  // The two engines draw a list of another height, so the middles are compared.
  expect(order.middle).toBeCloseTo(columns.middle, 0);
  expect(order.right).toBeLessThan(375);
});
