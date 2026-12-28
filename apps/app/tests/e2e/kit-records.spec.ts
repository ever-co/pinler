// SPDX-License-Identifier: Apache-2.0
// Row, card and head of the six kinds of record: the same facts in each, whatever the width, with long names and with
// nothing beside them.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const kinds = ['person', 'company', 'message', 'campaign', 'source', 'result'] as const;
const never: Readonly<Record<(typeof kinds)[number], string>> = {
  person: 'Subscribed to Product news',
  company: 'Their site, 2 December',
  message: 'Not approved',
  campaign: 'Goal: 40 trials by 31 January',
  source: 'Read by the site reader on 12 December',
  result: '12 of 214 people who got the e-mail',
};
const formOf = (page: Page, form: 'Rows' | 'Cards' | 'Heads', beside: 'with facts of other parts' | 'with long names and nothing beside them') =>
  page.getByRole('region', { name: `${form}: ${beside}` });
const isAsWideAsThePage = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);

test.beforeEach(({ openAs }) => openAs('key', '/kit/records'));

test('each kind says in every form what it is never shown without', async ({ page }) => {
  for (const form of ['Rows', 'Cards', 'Heads'] as const) {
    const shown = formOf(page, form, 'with facts of other parts');
    for (const kind of kinds) await expect(shown.locator(`[data-record="${kind}"]`)).toContainText(never[kind]);
    await expect(shown.getByRole('button')).toHaveCount(kinds.length);
  }
});

test('a result nobody measured is no 0, and a record nobody knows more about has no empty places', async ({ page }) => {
  for (const form of ['Rows', 'Cards', 'Heads'] as const) {
    const shown = formOf(page, form, 'with long names and nothing beside them');
    await expect(shown.locator('[data-record="result"]')).toContainText('Not measured');
    await expect(shown.locator('dl')).toHaveCount(0);
  }
});

test('the facts stand beside the record where there is room, and under it on a phone', async ({ page }) => {
  const row = formOf(page, 'Rows', 'with facts of other parts').locator('[data-record="person"]');
  const placeOf = async (selector: string) => {
    const box = await row.locator(selector).boundingBox();
    if (!box) throw new Error(`${selector} is not drawn`);
    return box;
  };
  await page.setViewportSize({ width: 1440, height: 900 });
  const name = row.getByRole('link', { name: 'Ines Duarte' });
  await expect.poll(async () => (await placeOf('dl')).x).toBeGreaterThan((await name.boundingBox())?.x ?? 0);
  expect((await placeOf('button')).x).toBeGreaterThan((await placeOf('dl')).x);
  await page.setViewportSize({ width: 375, height: 812 });
  await expect.poll(async () => (await placeOf('dl')).x).toBe((await name.boundingBox())?.x);
  expect((await placeOf('button')).y).toBeGreaterThan((await placeOf('dl')).y);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in ${colorScheme}, and nothing wider than the page at any width`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    for (const width of [1440, 1000, 700, 375, 320]) {
      await page.setViewportSize({ width, height: 900 });
      await expect.poll(() => isAsWideAsThePage(page), `at ${width} px`).toBe(true);
      if (width === 1440 || width === 375) await noSeriousFinding(page);
    }
  });
}
