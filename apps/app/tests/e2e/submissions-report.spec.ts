// SPDX-License-Identifier: Apache-2.0
// The report of every entry: printed, downloaded as a file, and read by someone outside the workspace from a link.
import { readFile } from 'node:fs/promises';
import type { Route } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { expectSignInScreen } from './stand-ins.ts';

const submissions = '/projects/harbor-cafe/submissions';
const printed = '/print/submissions/harbor-cafe';
const unavailable = 'This shared report is unavailable. Ask its owner for a fresh link.';

test('the printed report signs in first, lists every entry with the site figures as read, and prints on light paper', async ({ page, openAs }) => {
  await openAs('nobody', printed);
  await expectSignInScreen(page);
  await openAs('key', submissions);
  await page.getByRole('link', { name: 'Print report' }).click();
  await expect(page).toHaveURL(printed);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Harbor Menu submissions report');
  await expect(page).toHaveTitle('Submissions report · Ever Pinler');
  await expect(page.getByRole('link', { name: 'Back to Submissions' })).toHaveAttribute('href', submissions);
  await expect(page.getByText('4 entries · generated')).toBeVisible();
  await expect(page.getByRole('table', { name: 'Submissions' }).getByRole('row')).toHaveCount(5);
  const listed = page.getByRole('row', { name: /Cafe Launches/ });
  await expect(listed).toContainText('Link not followed');
  await expect(listed.getByRole('link')).toHaveAttribute('href', 'https://cafe-launches.example.com/harbor-menu');
  await expect(page.getByRole('row', { name: /Awesome Menus/ })).toContainText('Not sent');
  const site = page.getByRole('region', { name: 'Product site' });
  await expect(site).toContainText(/harbor-cafe\.example\.com before the first entry went out on Dec 4, 2026/);
  await expect(site).toContainText('18 more referring domains than before.');
  await expect(site).not.toContainText('Measure');
  await noSeriousFinding(page);
  await page.emulateMedia({ media: 'print', colorScheme: 'dark' });
  const paper = await page.evaluate(() => ({
    page: getComputedStyle(document.body).backgroundColor,
    text: getComputedStyle(document.querySelector('main') ?? document.body).color,
    wordmark: getComputedStyle(document.querySelector('.brand-letters') ?? document.body).printColorAdjust,
  }));
  expect(paper).toEqual({ page: 'rgb(255, 255, 255)', text: 'rgb(24, 24, 27)', wordmark: 'exact' });
});

test('the report downloads as a file for spreadsheets, one line per entry', async ({ page, openAs }) => {
  await openAs('key', submissions);
  const saved = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download CSV' }).click();
  const file = await saved;
  expect(file.suggestedFilename()).toBe('submissions-report-harbor-cafe.csv');
  const lines = (await readFile(await file.path(), 'utf8')).slice(1).trimEnd().split('\r\n');
  expect(lines).toHaveLength(5);
  expect(lines[0]).toMatch(/^"destination","destination_kind","method","state","sent_by","address",/);
  const listed = lines.find((line) => line.startsWith('"Cafe Launches"'));
  expect(listed).toContain('"listed","manual","https://cafe-launches.example.com/harbor-menu"');
  expect(listed).toMatch(/"not followed","yes"$/);
});

test('a client reads the report from a shared link until the owner stops it, and no address holds the token', async ({ page, openAs }) => {
  const addresses: string[] = [];
  page.on('request', (request) => addresses.push(request.url()));
  await openAs('key', submissions);
  const share = page.getByRole('button', { name: 'Share report' });
  await share.click();
  await expect(share).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByText(/^Someone outside the workspace, such as a client/)).toBeVisible();
  await page.getByLabel('Link works for').selectOption({ label: '1 day' });
  await page.getByRole('button', { name: 'Create link' }).click();
  const link = await page.getByLabel('Shared link').inputValue();
  expect(link).toMatch(/\/shared\/submissions\/harbor-cafe#pssr_[A-Za-z0-9_-]{43}$/);
  await expect(page.getByText(/^It works until .+\. Pinler shows the link only now/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Create a new link' })).toBeVisible();
  await noSeriousFinding(page);

  const opened = link.slice(link.indexOf('/shared/'));
  await openAs('nobody', opened);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Harbor Menu submissions report');
  await expect(page).toHaveTitle('Shared submissions report · Ever Pinler');
  await expect(page.getByText('Read the menu and opening hours of a cafe from any app.')).toBeVisible();
  await expect(page.getByRole('table', { name: 'Submissions' }).getByRole('row')).toHaveCount(5);
  await expect(page.getByRole('region', { name: 'Product site' })).toContainText('18 more referring domains than before.');
  await expect(page.getByText(/^This link works until /)).toBeVisible();
  await expect(page.getByRole('link', { name: 'Back to Submissions' })).toHaveCount(0);
  await noSeriousFinding(page);

  await openAs('key', submissions);
  await page.getByRole('button', { name: 'Share report' }).click();
  await expect(page.getByText(/^A link works until .+\. A new link stops it/)).toBeVisible();
  await page.getByRole('button', { name: 'Stop sharing' }).click();
  await expect(page.getByRole('button', { name: 'Create link' })).toBeVisible();
  await expect(page.getByLabel('Shared link')).toHaveCount(0);
  await openAs('nobody', opened);
  await expect(page.getByRole('alert')).toHaveText(unavailable);
  expect(addresses.filter((address) => address.includes('pssr_'))).toEqual([]);
});

test('an incomplete or stale link says what to do', async ({ page, openAs }) => {
  await openAs('nobody', '/shared/submissions/harbor-cafe');
  await expect(page.getByRole('main').getByRole('alert')).toHaveText("Open the complete link the report's owner sent you.");
  await page.evaluate(() => {
    window.location.hash = `pssr_${'z'.repeat(43)}`;
  });
  await expect(page.getByRole('alert')).toHaveText(unavailable);
});

test('only an answer that there is no report ends the link, and every other failure offers to load it again', async ({ page, openAs }) => {
  await openAs('key', submissions);
  await page.getByRole('button', { name: 'Share report' }).click();
  await page.getByRole('button', { name: 'Create link' }).click();
  const link = await page.getByLabel('Shared link').inputValue();

  const refused = (status: number, message: string) => (route: Route) => route.fulfill({ status, json: { status, code: 'refused', message } });
  let answer = refused(503, 'The database is starting.');
  await page.route('**/api/v1/shared/submission-reports/**', (route) => answer(route));
  await openAs('nobody', link.slice(link.indexOf('/shared/')));
  const alert = page.getByRole('alert');
  const again = alert.getByRole('button', { name: 'Try again' });
  const entries = page.getByRole('table', { name: 'Submissions' });
  await expect(alert).toHaveText('This report could not be loaded now. Try again');
  await noSeriousFinding(page);

  answer = refused(429, 'Too many requests. Try again in 40 seconds.');
  await again.focus();
  await page.keyboard.press('Enter');
  await expect(alert).toHaveText('This report could not be loaded now. Too many requests. Try again in 40 seconds. Try again');
  await expect(again).toBeFocused();

  answer = (route) => route.abort();
  await again.click();
  await expect(alert).toHaveText('This report could not be loaded now. Check your internet connection. Try again');

  answer = (route) => route.continue();
  await again.click();
  await expect(entries.getByRole('row')).toHaveCount(5);
  await expect(alert).toHaveCount(0);

  answer = refused(404, 'Report was not found.');
  await page.reload();
  await expect(alert).toHaveText(unavailable);
  await expect(page.getByRole('button', { name: 'Try again' })).toHaveCount(0);
  await expect(entries).toHaveCount(0);
});

test('a maintainer turns on the listing badge, replaces its address and turns it off', async ({ page, openAs }) => {
  await openAs('key', submissions);
  const badge = page.getByRole('button', { name: 'Badge', exact: true });
  await badge.click();
  await expect(badge).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByText(/^A badge for your README or website/)).toBeVisible();
  await page.getByRole('button', { name: 'Turn on the badge' }).click();
  const code = page.getByLabel('Markdown');
  await expect(code).toHaveValue(/^\[!\[Sites that list this product\]\(http:\/\/[^)]+\/listed\/plb_[A-Za-z0-9_-]{22}\/badge\.svg\)\]\(/);
  await expect(page.getByLabel('HTML')).toHaveValue(/^<a href="[^"]+\/listed\/plb_[A-Za-z0-9_-]{22}"><img src=/);
  const image = page.getByRole('img', { name: 'Open the public listings page' });
  await expect.poll(() => image.evaluate((node: HTMLImageElement) => node.naturalWidth)).toBeGreaterThan(0);
  await expect(page.getByRole('link', { name: 'Open the public listings page' })).toHaveAttribute('href', /^\/listed\/plb_/);
  await expect(page.getByText(/^The number follows Pinler's listing checks/)).toBeVisible();
  await noSeriousFinding(page);

  const first = await code.inputValue();
  await page.getByRole('button', { name: 'Replace the address' }).click();
  await expect(code).not.toHaveValue(first);
  const [, firstImage = ''] = /\]\((http[^)]+badge\.svg)\)/.exec(first) ?? [];
  expect((await page.request.get(firstImage)).status()).toBe(404);

  await page.getByRole('button', { name: 'Turn off the badge' }).click();
  await expect(page.getByRole('button', { name: 'Turn on the badge' })).toBeVisible();
  await expect(code).toHaveCount(0);
  await page.getByRole('button', { name: 'Share report' }).click();
  await expect(badge).toHaveAttribute('aria-expanded', 'false');
  await expect(page.getByRole('button', { name: 'Turn on the badge' })).toHaveCount(0);
});
