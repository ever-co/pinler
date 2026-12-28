// SPDX-License-Identifier: Apache-2.0
// What waits for a person, the steps of a path, a count with its bar and a switch with its name: every choice by
// keyboard and by its name, at every width and in both themes. Plans have a page of their own (`kit-plans.spec.ts`).
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const asks = 'Ines Duarte asks if two teams can share one plan';
const rowOf = (page: Page, sentence: string) =>
  page.getByRole('list', { name: 'What waits' }).getByRole('listitem').filter({ hasText: sentence });
const moreOf = (page: Page, sentence: string) => page.getByRole('button', { name: `More for: ${sentence}` });
const isAsWideAsThePage = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);

async function openMenuByKey(page: Page, sentence: string) {
  await moreOf(page, sentence).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitem', { name: 'Tomorrow' })).toBeFocused();
}

test.beforeEach(({ openAs }) => openAs('key', '/kit/turns'));

test('a row has one button that leads to the decision, and says what it belongs to', async ({ page }) => {
  const row = rowOf(page, asks);
  await expect(row).toContainText('Inbox · Since yesterday 16:20');
  await expect(row.getByRole('link', { name: 'Answer' })).toHaveAccessibleDescription(asks);
  await expect(rowOf(page, 'E-mail 2 of Winter trials')).toContainText('Given to Mara Lind');
  await rowOf(page, 'Take over the corrections').getByRole('button', { name: 'Take over', exact: true }).click();
  await expect(page.getByRole('status')).toHaveText('Taken over');
});

test('the small menu puts a row off or away by keyboard, and the focus goes back to its button', async ({ page }) => {
  await openMenuByKey(page, asks);
  await expect(page.getByRole('menuitem')).toHaveText(['Tomorrow', 'Next week', 'Give to…', 'Not needed']);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('status')).toHaveText(`Put off to next week: ${asks}`);
  await expect(moreOf(page, asks)).toBeFocused();

  await openMenuByKey(page, asks);
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('status')).toHaveText(`Not needed: ${asks}`);
});

test('"Give to…" asks for the person by keyboard, and closing it changes nothing', async ({ page }) => {
  const dialog = page.getByRole('dialog', { name: 'Give to somebody else' });
  const openDialog = async () => {
    await openMenuByKey(page, asks);
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(dialog).toContainText(asks);
  };
  await openDialog();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(moreOf(page, asks)).toBeFocused();
  await expect(page.getByRole('status')).toHaveText('Nothing chosen yet');

  await openDialog();
  await dialog.getByRole('combobox', { name: 'Person' }).selectOption('Tomas Reyl');
  await dialog.getByRole('button', { name: 'Give', exact: true }).press('Enter');
  await expect(page.getByRole('status')).toHaveText(`Given to Tomas Reyl: ${asks}`);
  await expect(moreOf(page, asks)).toBeFocused();
});

test('where nobody else may decide, the menu does not offer to give the row away', async ({ page }) => {
  await moreOf(page, 'Take over the corrections of the profile').click();
  await expect(page.getByRole('menuitem')).toHaveText(['Tomorrow', 'Next week', 'Not needed']);
});

test('every step says in words where it stands, and only the one in hand is marked', async ({ page }) => {
  const steps = page.getByRole('list', { name: 'First steps' }).getByRole('listitem');
  await expect(steps).toContainText(['Done', 'Now', 'Not possible yet', 'Not yet']);
  await expect(steps.and(page.locator('[aria-current="step"]'))).toContainText(['Say what you sell']);
});

test('a count writes large numbers with their marks, and its bar moves with it', async ({ page }) => {
  const count = page.getByRole('region', { name: 'Count with a bar' });
  const bar = count.locator('progress').first();
  const sent = { before: '231 of 2,316', after: '731 of 2,316' };
  await expect(count.getByText(sent.before)).toBeVisible();
  await expect(bar).toHaveJSProperty('value', 231);
  await count.getByRole('button', { name: 'Send 500 more' }).click();
  await expect(count.getByText(sent.after)).toBeVisible();
  await expect(bar).toHaveJSProperty('value', 731);
  await expect(bar).toHaveJSProperty('max', 2316);
});

test('a switch is found by its name, and the name and the space bar turn it', async ({ page }) => {
  const singleKeys = page.getByRole('switch', { name: 'Single keys' });
  await expect(singleKeys).toBeChecked();
  await expect(singleKeys).toHaveAccessibleDescription(/never work while you write/);
  await page.getByText('Single keys', { exact: true }).click();
  await expect(singleKeys).not.toBeChecked();
  await singleKeys.focus();
  await page.keyboard.press('Space');
  await expect(singleKeys).toBeChecked();
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in ${colorScheme}, and nothing wider than the page at any width`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    for (const width of [1440, 1000, 700, 375, 320]) {
      await page.setViewportSize({ width, height: 900 });
      await expect.poll(() => isAsWideAsThePage(page), `at ${width} px`).toBe(true);
      if (width === 1440 || width === 375) await noSeriousFinding(page);
    }
    await moreOf(page, asks).click();
    await noSeriousFinding(page);
  });
}
