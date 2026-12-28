// SPDX-License-Identifier: Apache-2.0
// What the research of a project adds up to, on its overview: its runs, the authority of its site, what answers and
// results say, and the way from a position to the finding it stands on.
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

const part = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
/** The number under a name in a band of figures. */
const figure = (page: Page, name: string) => page.locator('dl > div').filter({ has: page.getByText(name, { exact: true }) }).locator('dd');

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test('the overview says what the research of a project adds up to', async ({ page, openAs }, testInfo) => {
  await openAs('key', `${project}/overview`);
  await expect(figure(page, 'Research runs')).toHaveText(/^\d+$/);
  await expect(figure(page, 'Completed')).toHaveText(/^\d+$/);
  await expect(figure(page, 'Active schedules')).toHaveText(/^\d+$/);
  await expect(figure(page, 'Open actions')).toHaveText(/^\d+$/);
  const authority = part(page, 'Site authority');
  await expect(authority).toContainText('412 / 1,000');
  await expect(authority).toContainText('Change +14');
  await expect(authority).toContainText('Change -4');
  await expect(authority).toContainText('harbor-cafe.example.com, measured on Dec 14, 2026 by made-up-index.');
  const coverage = page.getByRole('table', { name: 'Answer coverage' });
  await expect(coverage.getByRole('row', { name: /^Made-up assistant/ })).toContainText('15 / 24');
  await expect(coverage.getByRole('row', { name: /^Made-up search/ })).toContainText('Unknown');
  await expect(coverage.getByRole('row', { name: /^Unknown engine/ })).toContainText('Unknown method');
  await expect(page.getByRole('heading', { name: 'Cited domains' })).toBeVisible();
  await expect(page.getByText('guide.example.com')).toBeVisible();
  await inBothThemes(page, 'figures', testInfo.project.name);
  await page.getByRole('link', { name: 'Open action plan' }).click();
  await expect(page).toHaveURL(`${project}/actions`);
});

test('the figures stand one below the other when Ever SI takes the room beside them', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize({ width: 1200, height: 900 });
  await openAs('key', `${project}/overview`);
  const topOf = async (name: string) => (await part(page, name).boundingBox())?.y ?? 0;
  await expect(part(page, 'Site authority')).toBeVisible();
  expect(await topOf('Site authority')).toBe(await topOf('Research'));

  await page.getByRole('navigation', { name: 'Project navigation' }).getByRole('button', { name: 'Ever SI', exact: true }).click();
  await expect(page.getByRole('complementary', { name: 'Ever SI', exact: true })).toBeVisible();
  expect(await topOf('Site authority')).toBeGreaterThan(await topOf('Research'));
  await part(page, 'Site authority').scrollIntoViewIfNeeded();
  if (pictures) await page.screenshot({ path: `${pictures}/${testInfo.project.name}-figures-beside-si.png` });
});

test('a keyword says where it stands, and leads to the finding', async ({ page, openAs }) => {
  await openAs('key', `${project}/overview`);
  const positions = page.getByRole('table', { name: 'Organic positions' });
  const labels = {
    'breakfast near the harbor': 'Position 5',
    'cafe with a sea view': 'Absent from 8 inspected results',
    'best flat white': 'Site listed without a position',
    'vegan breakfast harbor': 'Partial organic results',
    'cafe open on sunday': 'No organic results returned',
    'quiet cafe to work': 'Position unknown',
  };
  for (const [keyword, label] of Object.entries(labels)) {
    await expect(positions.getByRole('row').filter({ hasText: keyword }).getByRole('link', { name: label })).toBeVisible();
  }
  await positions.getByRole('link', { name: 'Position 5' }).click();
  await expect(page).toHaveURL(`${project}/runs/${runIds.keywords}#finding-2`);
  await expect(page.locator('#finding-2')).toContainText('breakfast near the harbor');
});

test('the overview names the newest runs, and leads to each and to all of them', async ({ page, openAs }, testInfo) => {
  await openAs('key', `${project}/overview`);
  const recent = part(page, 'Recent research');
  const runs = recent.getByRole('listitem');
  await expect(runs).toHaveCount(6);
  const newest = runs.first().getByRole('link');
  await expect(newest).toHaveAttribute('href', new RegExp(`^${project}/runs/`));
  const address = (await newest.getAttribute('href')) ?? '';
  await recent.scrollIntoViewIfNeeded();
  if (pictures) await page.screenshot({ path: `${pictures}/${testInfo.project.name}-recent-research.png` });
  await newest.click();
  await expect(page).toHaveURL(address);
  await expect(page.getByRole('heading', { name: 'Run evidence' })).toBeVisible();
  await page.goBack();
  await recent.getByRole('link', { name: 'View history' }).click();
  await expect(page).toHaveURL(`${project}/runs`);
});

test('another period counts what was measured in it', async ({ page, openAs }) => {
  await openAs('key', `${project}/overview`);
  await expect(figure(page, 'Research runs')).toHaveText(/^\d+$/);
  const month = Number(await figure(page, 'Research runs').innerText());
  await page.getByLabel('Reporting period').selectOption('Last 7 days');
  await expect.poll(async () => Number(await figure(page, 'Research runs').innerText())).toBeLessThan(month);
});

test('a project without research says how to measure its site, also on a phone', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize(phone);
  await openAs('key', '/projects/green-bikes/overview');
  await expect(figure(page, 'Research runs')).toHaveText('0');
  await expect(part(page, 'Site authority')).toContainText('No backlink measurement yet');
  await expect(page.getByRole('table', { name: 'Answer coverage' })).toHaveCount(0);
  const recent = part(page, 'Recent research');
  await expect(recent.getByRole('heading', { name: 'No research runs yet' })).toBeVisible();
  await expect(recent.getByText(/^Run a page audit or visibility check for .+\.$/)).toBeVisible();
  await expect(recent.getByRole('link', { name: 'Choose research' })).toHaveAttribute('href', '/projects/green-bikes/research');
  await inBothThemes(page, 'figures-empty-phone', testInfo.project.name);
  await page.goto(`${project}/overview`);
  await expect(page.getByRole('table', { name: 'Answer coverage' })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(phone.width);
  await inBothThemes(page, 'figures-phone', testInfo.project.name);
});
