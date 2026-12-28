// SPDX-License-Identifier: Apache-2.0
// The briefs of a project: made from a completed run, read with their evidence, and handed on as a file.
import { readFile } from 'node:fs/promises';
import type { Page } from '@playwright/test';
import { briefIds, runIds } from '../stand-in/research.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const project = '/projects/harbor-cafe';
const brief = `brief-${briefIds.audit}`;
/** Where the pictures of the screens go when a person asks for them. */
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;

/** Every text reaches its contrast in the light theme and in the dark one; the pictures show both. */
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

test('a completed run becomes a brief, which opens on its page', async ({ page, openAs }) => {
  await openAs('key', `${project}/runs/${runIds.keywords}`);
  await page.getByRole('button', { name: 'Prepare brief' }).click();
  await expect(page).toHaveURL(new RegExp(`${project}/briefs#brief-`));
  const made = page.getByRole('article', { name: 'Harbor Cafe · keywords research brief' });
  await expect(made).toBeInViewport();
  await expect(made.getByRole('table', { name: 'Observations' }).locator('tbody tr')).toHaveCount(8);
  await expect(page.getByRole('article')).toHaveCount(2);

  // A run keeps one brief, so asking again leads to the one it has.
  await made.getByRole('link', { name: 'Source run' }).click();
  await expect(page).toHaveURL(`${project}/runs/${runIds.keywords}`);
  await page.getByRole('button', { name: 'Prepare brief' }).click();
  await expect(page.getByRole('article')).toHaveCount(2);
});

test('a brief is read with its evidence, and a mark leads to its finding in that brief', async ({ page, openAs }, testInfo) => {
  await openAs('key', `${project}/briefs`);
  const kept = page.getByRole('article', { name: 'Harbor Cafe · audit research brief' });
  await expect(kept).toContainText('5 observations');
  await expect(kept).toContainText('3 recommendations');
  await expect(kept.getByRole('heading', { name: 'Recommendations' })).toBeHidden();
  await kept.getByText('Read brief').click();
  await kept.getByRole('link', { name: 'Evidence 4' }).click();
  await expect(page).toHaveURL(`${project}/briefs#${brief}-finding-4`);
  await expect(page.locator(`#${brief}-finding-4`)).toBeInViewport();
  await inBothThemes(page, 'briefs', testInfo.project.name);

  await page.goto(`${project}/briefs#${brief}`);
  await page.reload();
  await expect(kept.getByRole('heading', { name: 'Recommendations' })).toBeVisible();
  await expect(kept).toBeFocused();
});

test('an address of the old app opens the finding it named, in a run and in a brief', async ({ page, openAs }) => {
  await openAs('key', `${project}/runs/${runIds.keywords}#run-${runIds.keywords}-observation-3`);
  await expect(page.locator('#finding-4')).toBeFocused();
  await expect(page).toHaveURL(`${project}/runs/${runIds.keywords}#finding-4`);

  await openAs('key', `${project}/briefs#${brief}-observation-3`);
  await expect(page.locator(`#${brief}-finding-4`)).toBeFocused();
  await expect(page).toHaveURL(`${project}/briefs#${brief}-finding-4`);
});

test('a brief is saved as a file with all its evidence', async ({ page, openAs }) => {
  await openAs('key', `${project}/briefs`);
  const [file] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Download JSON' }).click()]);
  expect(file.suggestedFilename()).toBe(`research-brief-${briefIds.audit}.json`);
  const kept: unknown = JSON.parse(await readFile(await file.path(), 'utf8'));
  expect(kept).toMatchObject({ id: briefIds.audit, runId: runIds.audit, title: 'Harbor Cafe · audit research brief' });
  expect((kept as { observations: unknown[] }).observations).toHaveLength(5);
});

test('a project without briefs leads to its runs, also on a phone', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('key', '/projects/green-bikes/briefs');
  await expect(page.getByRole('heading', { name: 'No research briefs yet' })).toBeVisible();
  await expect(page.getByText('Open a completed run to prepare a brief from its evidence.')).toBeVisible();
  await inBothThemes(page, 'briefs-empty-phone', testInfo.project.name);
  await page.getByRole('link', { name: 'View run history' }).click();
  await expect(page).toHaveURL('/projects/green-bikes/runs');

  await page.goto(`${project}/briefs#${brief}`);
  await expect(page.getByRole('heading', { name: 'Recommendations' })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await inBothThemes(page, 'briefs-phone', testInfo.project.name);
});
