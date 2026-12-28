// SPDX-License-Identifier: Apache-2.0
// The research packs under the watchlist: what a pack would save, whether it is there already, and saving what is missing.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { countOf } from './lost-answer.ts';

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

const packsOf = (page: Page) => page.getByRole('group').filter({ has: page.getByRole('heading', { name: 'Research packs' }) });

async function openPacks(page: Page) {
  await page.getByRole('heading', { name: 'Research packs' }).click();
  await expect(page.getByLabel('Choose a pack')).toHaveValue('retail-discovery');
}

test('a pack shows what it would save and saves it without starting a run', async ({ page, openAs }, testInfo) => {
  await openAs('key', '/projects/green-bikes/watchlist');
  await openPacks(page);
  const packs = packsOf(page);
  await expect(packs.getByText('Industry pack · en · Revision 1')).toBeVisible();
  await expect(packs.getByText('green-bikes.example.com return policy', { exact: true })).toBeVisible();
  await expect(packs.getByText('Made-up keywords · Rank tracking · Setup required')).toBeVisible();
  await expect(packs.getByText('Made-up audit · Page audit · Ready')).toBeVisible();
  await expect(packs.getByText('Saving checks uses no supplier credits. Run or schedule them from the Watchlist.')).toBeVisible();
  await inBothThemes(page, 'packs', testInfo.project.name);

  const runs = await countOf(page, 'green-bikes', 'runs');
  await packs.getByRole('button', { name: 'Add 3 checks to Watchlist' }).click();
  await expect(packs.getByRole('status')).toHaveText('3 checks added to the Watchlist.');
  await expect(packs.getByRole('button', { name: 'All checks saved' })).toBeDisabled();
  await expect(packs.getByText(/ · On Watchlist$/)).toHaveCount(3);
  await expect(page.getByRole('button', { name: 'Run now' })).toHaveCount(3);
  await inBothThemes(page, 'packs-saved', testInfo.project.name);
  await page.reload();
  await expect(page.getByRole('button', { name: 'Set schedule' })).toHaveCount(3);
  expect(await countOf(page, 'green-bikes', 'runs')).toBe(runs);
});

test('a check somebody changed stays as it is', async ({ page, openAs }) => {
  await openAs('key', '/projects/harbor-cafe/watchlist');
  await openPacks(page);
  const packs = packsOf(page);
  await expect(packs.getByText('Made-up audit · Page audit · Ready · Your saved version is preserved')).toBeVisible();
  await packs.getByRole('button', { name: 'Add 2 checks to Watchlist' }).click();
  await expect(packs.getByRole('status')).toHaveText('2 checks added to the Watchlist.');
  await expect(packs.getByText('Made-up audit · Page audit · Ready · Your saved version is preserved')).toBeVisible();
});

test('a pack of another country says which one it needs, also on a phone', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize(phone);
  await openAs('key', '/projects/harbor-cafe/watchlist');
  await openPacks(page);
  await inBothThemes(page, 'packs-phone', testInfo.project.name);
  await page.getByLabel('Choose a pack').selectOption('Spanish search');
  const packs = packsOf(page);
  await expect(packs.getByText('This pack requires ES · es. Your project uses US · en.')).toBeVisible();
  await expect(packs.getByRole('button', { name: /to Watchlist/ })).toHaveCount(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test('a pack that changed meanwhile says so and is read again', async ({ page, openAs }) => {
  await page.route('**/packs/retail-discovery/apply', (route) =>
    route.fulfill({ status: 409, json: { status: 409, code: 'conflict', message: 'Pack revision changed. Preview again.' } }));
  await openAs('key', '/projects/green-bikes/watchlist');
  await openPacks(page);
  const packs = packsOf(page);
  const readAgain = page.waitForResponse('**/packs/retail-discovery');
  await packs.getByRole('button', { name: 'Add 3 checks to Watchlist' }).click();
  await readAgain;
  await expect(packs.getByRole('alert')).toContainText('Pack revision changed. Preview again.');
  await page.getByLabel('Choose a pack').selectOption('Spanish search');
  await expect(packs.getByRole('alert')).toHaveCount(0);
});
