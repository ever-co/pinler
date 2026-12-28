// SPDX-License-Identifier: Apache-2.0
// What answers said in one window of days against another: the windows, the counts, the questions and their evidence.
import type { AnswerCohortReport } from '@ever-pinler/runtime-api-client/api';
import type { Page } from '@playwright/test';
import { firstSample } from '../stand-in/research-cohorts.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const phone = { width: 375, height: 812 };
/** Where the pictures of the screens go when a person asks for them. */
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;
const page1 = '/projects/harbor-cafe/answer-cohorts';
const winter = `${page1}?baselineFrom=2025-01-01&baselineTo=2025-01-31&currentFrom=2025-02-01&currentTo=2025-02-28`;

async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png`, fullPage: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

async function chooseWindows(page: Page, windows: Record<string, string>) {
  for (const [label, date] of Object.entries(windows)) await page.getByLabel(label, { exact: true }).fill(date);
  await page.getByRole('button', { name: 'Compare windows' }).click();
}

test('compares two windows and opens the runs behind the counts', async ({ page, openAs }, testInfo) => {
  await openAs('key', page1);
  await expect(page.getByRole('heading', { name: 'No answer samples in either window' })).toBeVisible();
  await chooseWindows(page, { 'baseline from': '2025-01-01', 'baseline to': '2025-01-31', 'current from': '2025-01-31', 'current to': '2025-02-28' });
  await expect(page.getByRole('alert')).toHaveText('The baseline must end before the current window begins.');
  await expect(page.getByLabel('baseline from', { exact: true })).toHaveValue('2025-01-01');
  await chooseWindows(page, { 'current from': '2025-02-01' });
  await expect(page.getByText(/^1 of 12$/)).toBeVisible();

  const pair = page.getByRole('article').filter({ hasText: 'Comparable' });
  await expect(pair.getByRole('row', { name: /Brand mentioned/ })).toContainText('2 / 2');
  const cited = pair.getByRole('row', { name: /Site cited/ });
  await expect(cited).toContainText('1 / 1');
  await expect(cited).toContainText('1 unknown');
  await expect(cited).toContainText(/\+100 pp$/);
  const incomplete = page.getByRole('article').filter({ hasText: 'Incomplete settings' });
  await expect(incomplete.getByRole('row', { name: /Site cited/ })).toContainText('Unknown');
  await expect(incomplete.getByRole('row', { name: /Site cited/ })).toContainText('0 known · 1 unknown');
  await inBothThemes(page, 'cohorts', testInfo.project.name);

  await pair.getByText('Run evidence', { exact: true }).click();
  await pair.getByRole('button', { name: 'Older evidence' }).click();
  await expect(pair.getByText('Page 2 of 2')).toBeVisible();
  await expect(pair.getByText('No more samples in this window')).toBeVisible();
  const evidence = pair.getByRole('link', { name: new RegExp(firstSample.slice(0, 8)) });
  await expect(evidence).toHaveAttribute('href', `/projects/harbor-cafe/runs/${firstSample}`);
  await inBothThemes(page, 'cohorts-evidence', testInfo.project.name);
  await evidence.click();
  await expect(page).toHaveURL(new RegExp(`/runs/${firstSample}$`));
  await page.goBack();
  await expect(page.getByLabel('baseline from', { exact: true })).toHaveValue('2025-01-01');
  await expect(page.getByText(/^1 of 12$/)).toBeVisible();
});

test('reads the next groups with the same windows, and new windows start at the first page', async ({ page, openAs }) => {
  await openAs('key', winter);
  await expect(page.getByText(/^1–10 of 12$/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Previous groups' })).toBeDisabled();
  await page.getByRole('button', { name: 'Next groups' }).click();
  await expect(page.getByText(/^11–12 of 12$/)).toBeVisible();
  await expect(page.getByRole('article')).toHaveCount(2);
  await expect(page.getByLabel('current to', { exact: true })).toHaveValue('2025-02-28');
  await expect(page).toHaveURL(/offset=10/);
  await chooseWindows(page, { 'current to': '2025-02-20' });
  await expect(page.getByText(/^1–10 of 12$/)).toBeVisible();
  await expect(page).not.toHaveURL(/offset=/);
  await page.goto(`${winter}&offset=40`);
  await page.getByRole('button', { name: 'Return to the first page' }).click();
  await expect(page.getByText(/^1–10 of 12$/)).toBeVisible();
});

test('a comparison that fails can be asked again', async ({ page, openAs }) => {
  let isDown = true;
  await page.route('**/api/v1/projects/*/answer-cohorts?*', (route) => {
    if (!isDown) return route.continue();
    return route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message: 'Service temporarily unavailable' } });
  });
  await openAs('key', winter);
  await expect(page.getByRole('alert')).toHaveText('Service temporarily unavailable');
  isDown = false;
  await page.getByRole('button', { name: 'Retry comparison' }).click();
  await expect(page.getByText(/^1 of 12$/)).toBeVisible();
});

test('a signal nobody knows is named, and older evidence that fails can be read again', async ({ page, openAs }) => {
  let isDown = true;
  await page.route('**/api/v1/projects/*/answer-cohorts?*', async (route) => {
    const isOlder = Number(new URL(route.request().url()).searchParams.get('evidenceOffset')) > 0;
    if (isOlder && isDown) return route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message: 'Service temporarily unavailable' } });
    const response = await route.fetch();
    const report = (await response.json()) as AnswerCohortReport;
    const pair = report.groups.find((group) => group.comparison.status === 'comparable');
    if (pair) {
      pair.baseline.citation = { positive: 0, known: 0, unknown: pair.baseline.returned };
      pair.comparison.citationDeltaPp = null;
    }
    return route.fulfill({ response, json: isOlder ? { ...report, groups: [] } : report });
  });
  await openAs('key', winter);
  const pair = page.getByRole('article').filter({ hasText: 'Comparable' });
  const cited = pair.getByRole('row', { name: /Site cited/ });
  await expect(cited.getByRole('img', { name: 'Change unavailable' })).toBeVisible();
  await expect(cited).toContainText('No known baseline signal');
  await pair.getByText('Run evidence', { exact: true }).click();
  await pair.getByRole('button', { name: 'Older evidence' }).click();
  await expect(pair.getByRole('alert')).toHaveText('Service temporarily unavailable');
  isDown = false;
  await pair.getByRole('button', { name: 'Retry evidence' }).click();
  await expect(pair.getByText('Research changed while this report was open. Reload the comparison to see the updated group.')).toBeVisible();
  await pair.getByRole('button', { name: 'Newer evidence' }).click();
  await expect(pair.getByText('Page 1 of 2')).toBeVisible();
});

test('windows without a pair to compare say so, on a phone too', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize(phone);
  await openAs('key', winter);
  await expect(page.getByText(/^1 of 12$/)).toBeVisible();
  await inBothThemes(page, 'phone-cohorts', testInfo.project.name);
  await chooseWindows(page, { 'current from': '2025-03-01', 'current to': '2025-03-31' });
  await expect(page.getByText(/No comparable prompt groups/)).toBeVisible();
  await expect(page.getByText('Baseline only', { exact: true }).first()).toBeVisible();
  await expect(page.getByText('No samples', { exact: true }).first()).toBeVisible();
  for (const width of [375, 320]) {
    await page.setViewportSize({ ...phone, width });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  }
});
