// SPDX-License-Identifier: Apache-2.0
// How the articles read: their contrast in both themes, and their width on a phone and beside Ever SI. With
// PINLER_CONTENT_SCREENSHOTS set to a folder, each situation is also kept as a picture.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const content = '/projects/harbor-cafe/content';
const pictures = process.env.PINLER_CONTENT_SCREENSHOTS;

async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-articles-${name}-${theme}.png`, fullPage: true });
  }
}

const fitsTheScreen = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
const panelOf = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
const rowOf = (page: Page, panel: string, headline: string) =>
  panelOf(page, panel)
    .getByRole('listitem')
    .filter({ has: page.getByRole('heading', { name: headline, exact: true }) });

async function openArticle(page: Page, headline: string) {
  const row = rowOf(page, 'Articles', headline);
  await row.getByRole('button', { name: 'Open' }).click();
  await expect(row.getByText('Written by')).toBeVisible();
  return row;
}

test.beforeEach(async ({ page }) => {
  // Each test reads the whole page twice for its contrast, which takes long on a busy machine.
  test.slow();
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

const sizes = { wide: { width: 1440, height: 900 }, phone: { width: 375, height: 812 } };

for (const width of ['wide', 'phone'] as const) {
  test(`an article that is held reads in both themes and fits the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('content', content);
    const row = await openArticle(page, 'A waiting list that fills gaps');
    await expect(row.getByText('Fix the checks marked to fix, then approve.')).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `held-${width}`, testInfo.project.name);
  });

  test(`an article to approve, with its versions, reads in both themes and fits the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('content', content);
    const row = await openArticle(page, 'Opening hours that fill the chair');
    await row.getByText('Earlier versions').click();
    await expect(row.getByText(/^Version 1 by your agent/)).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `open-${width}`, testInfo.project.name);
  });

  test(`the two forms of an article read in both themes and fit the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('content', content);
    const queued = rowOf(page, 'Writing queue', 'How to cut no-shows at a salon');
    await queued.getByRole('button', { name: 'Add article' }).click();
    await queued.getByText('What the article must follow').click();
    await expect(queued.getByText('Write a meta description of 70 to 160 characters.')).toBeVisible();
    const row = await openArticle(page, 'Reminders clients answer');
    await row.getByRole('button', { name: 'Edit' }).click();
    await expect(row.getByText(/^This version is approved\./)).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `forms-${width}`, testInfo.project.name);
  });
}

test('beside the open Ever SI an open article still fits its place', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize({ width: 1200, height: 900 });
  await openAs('content', content);
  await openArticle(page, 'Opening hours that fill the chair');
  await page.getByRole('button', { name: 'Ever SI' }).first().click();
  await expect(page.getByRole('complementary', { name: 'Ever SI' })).toBeVisible();
  expect(await fitsTheScreen(page)).toBe(true);
  await inBothThemes(page, 'beside-si', testInfo.project.name);
});
