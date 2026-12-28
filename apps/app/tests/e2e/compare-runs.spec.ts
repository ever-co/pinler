// SPDX-License-Identifier: Apache-2.0
// What changed on the page of a run since an earlier run that asked the same.
import type { Page } from '@playwright/test';
import { runIds } from '../stand-in/research.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const runPage = (id: string) => `/projects/harbor-cafe/runs/${id}`;
/** Where the pictures of the screens go when a person asks for them. */
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;
const comparison = (page: Page) => page.getByRole('region', { name: 'Baseline comparison' });
const baselineOf = (page: Page) => comparison(page).getByRole('combobox', { name: 'Baseline' });

async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png`, fullPage: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test('a run is compared with an earlier one of the same series', async ({ page, openAs }, testInfo) => {
  await openAs('key', runPage(runIds.week));
  await page.getByText('Compare with an earlier run').click();
  const part = comparison(page);
  const baselines = baselineOf(page);
  await expect(baselines.getByRole('option')).toHaveCount(20);
  await baselines.selectOption(runIds.weekBefore);
  const rows = part.getByRole('table', { name: 'Baseline comparison' }).locator('tbody tr');
  await expect(rows).toHaveCount(3);
  await expect(rows.nth(0)).toContainText('Description');
  await expect(rows.nth(0)).toContainText('Unavailable');
  await expect(rows.nth(0)).toContainText('Breakfast and lunch by the harbor.');
  for (const words of ['208', '214']) await expect(rows.nth(1)).toContainText(words);
  await expect(rows.nth(2)).toContainText('Images without a description');
  await expect(rows.nth(2)).toContainText('Unobserved');
  for (const heading of ['Changed observation', 'Baseline', 'Current']) {
    await expect(part.getByRole('columnheader', { name: heading })).toBeVisible();
  }
  await inBothThemes(page, 'run-compared', testInfo.project.name);
});

test('two runs that found the same say so, and a first run says there is none before it', async ({ page, openAs }) => {
  await openAs('key', runPage(runIds.nothing));
  await page.getByText('Compare with an earlier run').click();
  await expect(comparison(page)).toContainText('No earlier completed run uses these research settings.');

  const again = await page.request.post('/api/v1/projects/harbor-cafe/runs', {
    data: { providerId: 'made-up-audit', capability: 'audit', input: { url: 'https://harbor-cafe.example.com/menu', pages: 1 } },
  });
  const { id }: { id: string } = await again.json();
  await page.goto(runPage(id));
  await expect(page.getByRole('region', { name: 'Observations' }).getByRole('listitem')).toHaveCount(5);
  await page.getByText('Compare with an earlier run').click();
  await baselineOf(page).selectOption(runIds.audit);
  await expect(comparison(page)).toContainText('Observed values match the selected baseline.');
});
