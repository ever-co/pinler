// SPDX-License-Identifier: Apache-2.0
// Single keys: what each opens or moves, where none of them works, their list, and the switch in Preferences.
import type { Page } from '@playwright/test';
import { expect, test } from './browser.ts';
import { noSeriousFinding } from './accessibility.ts';
import { footButton, openFootMenu, projectMenu } from './menu.ts';

const project = '/projects/harbor-cafe';
const phone = { width: 375, height: 812 };
const list = (page: Page) => page.getByRole('dialog', { name: 'Keyboard shortcuts' });
const search = (page: Page) => page.getByRole('dialog', { name: 'Search pages and actions' });
const inbox = (page: Page) => page.getByRole('region', { name: 'Newest alerts' }).getByRole('listitem');

async function pressInTurn(page: Page, ...keys: string[]) {
  for (const key of keys) await page.keyboard.press(key);
}

/** None of the single keys does something here. */
async function expectNoKeys(page: Page) {
  const address = page.url();
  await pressInTurn(page, 'g', 'h', '?', 'j');
  await expect(list(page)).toHaveCount(0);
  expect(page.url()).toBe(address);
}

test('g and a letter open Home, Alerts and Research', async ({ page, openAs }) => {
  await openAs('account', `${project}/runs`);
  await expect(projectMenu(page)).toBeVisible();
  for (const [letter, leadsTo] of [['h', 'overview'], ['a', 'alerts'], ['r', 'research']] as const) {
    // The letter has to follow the "g" within a moment, and a busy test machine can be slower than that.
    await expect(async () => {
      await pressInTurn(page, 'g', letter);
      await expect(page).toHaveURL(`${project}/${leadsTo}`, { timeout: 2_000 });
    }).toPass();
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  }
  // Without the "g" before it, and for an area that has no page yet, a letter opens nothing.
  await pressInTurn(page, 'h', 'g', 'p');
  await expect(page).toHaveURL(`${project}/research`);
});

test('j and k move in the list of alerts, and Enter opens the row', async ({ page, openAs }) => {
  await openAs('account', `${project}/alerts`);
  const rows = inbox(page);
  await expect(rows.first()).toBeVisible();
  await page.keyboard.press('j');
  await expect(rows.first()).toBeFocused();
  await page.keyboard.press('k');
  await expect(rows.first()).toBeFocused();
  await page.keyboard.press('j');
  await expect(rows.nth(1)).toBeFocused();
  const leadsTo = await rows.nth(1).getByRole('link').first().getAttribute('href');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(leadsTo ?? '');
});

test('no key works in a field, in the chat or while a dialog is open', async ({ page, openAs }) => {
  await openAs('account', `${project}/research`);
  const field = page.getByRole('main').getByRole('textbox').first();
  await field.focus();
  await expectNoKeys(page);
  await expect(field).toHaveValue('gh?j');

  await page.keyboard.press('Control+/');
  const chat = page.getByRole('complementary', { name: 'Ever SI' });
  await chat.getByRole('button', { name: 'Close Ever SI' }).focus();
  await expectNoKeys(page);
  await page.keyboard.press('Control+/');
  await expect(chat).toBeHidden();

  await openFootMenu(page);
  await expectNoKeys(page);
});

test('no key works after a press in the chat, nor while the chat stands in the place of the page', async ({ page, openAs }) => {
  await openAs('account', `${project}/research`);
  await expect(projectMenu(page)).toBeVisible();
  await page.keyboard.press('Control+/');
  const chat = page.getByRole('complementary', { name: 'Ever SI' });
  // A press on words gives nothing the focus, as when the pressed button is gone afterwards.
  await chat.getByRole('heading').first().click();
  await expect.poll(() => page.evaluate(() => document.activeElement === document.body)).toBe(true);
  await expectNoKeys(page);
  await page.getByRole('heading', { level: 1 }).click();
  await page.keyboard.press('?');
  await expect(list(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(list(page)).toBeHidden();

  await page.setViewportSize({ width: 1000, height: 800 });
  await expect(page.getByRole('main')).toBeHidden();
  await expectNoKeys(page);
});

test('the question mark lists the keys of the open page', async ({ page, openAs }) => {
  await openAs('account', `${project}/alerts`);
  await expect(inbox(page).first()).toBeVisible();
  await page.keyboard.press('?');
  await expect(list(page).getByRole('heading', { level: 3 })).toHaveText(['Everywhere', 'Open a page', 'In the list on this page']);
  await expect(list(page).getByRole('term')).toHaveText([
    'Search pages and actions',
    'Open or close Ever SI',
    'Show these keys',
    'Home',
    'Alerts',
    'Research',
    'Next row',
    'Previous row',
    'Open the row',
  ]);
  await expectNoOtherList(page);
  await page.keyboard.press('Escape');
  await expect(list(page)).toBeHidden();

  // A page without a list and without a project names what is left.
  await page.goto('/preferences');
  await expect(page.getByRole('switch', { name: 'Single keys' })).toBeVisible();
  await page.keyboard.press('?');
  await expect(list(page).getByRole('term')).toHaveText(['Search pages and actions', 'Show these keys']);
});

/** A second "?" in the open list opens nothing on top of it. */
async function expectNoOtherList(page: Page) {
  await page.keyboard.press('?');
  await expect(list(page)).toHaveCount(1);
}

test('switched off in Preferences, only Ctrl K, Ctrl / and the list from the menu are left', async ({ page, openAs }) => {
  await openAs('account', '/preferences');
  const single = page.getByRole('switch', { name: 'Single keys' });
  await expect(single).toBeChecked();
  await single.press('Space');
  await expect(single).not.toBeChecked();
  await page.goto(`${project}/alerts`);
  await expect(inbox(page).first()).toBeVisible();
  await expectNoKeys(page);

  await page.keyboard.press('Control+k');
  await expect(search(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+/');
  await expect(page.getByRole('complementary', { name: 'Ever SI' })).toBeVisible();
  await page.keyboard.press('Control+/');

  const menu = await openFootMenu(page);
  await menu.getByRole('button', { name: 'Keyboard shortcuts' }).click();
  await expect(list(page).getByRole('term')).toHaveText(['Search pages and actions', 'Open or close Ever SI']);
  await expect(list(page)).toContainText('Single keys are off.');
  await page.keyboard.press('Escape');
  await expect(list(page)).toBeHidden();
  await expect(footButton(page)).toBeFocused();
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in the list of keys and in Preferences in ${colorScheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('account', `${project}/alerts`);
    await expect(inbox(page).first()).toBeVisible();
    for (const size of [{ width: 1440, height: 900 }, phone]) {
      await page.setViewportSize(size);
      const menu = await openFootMenu(page);
      await menu.getByRole('button', { name: 'Keyboard shortcuts' }).click();
      await expect(list(page)).toBeVisible();
      await noSeriousFinding(page);
      await page.keyboard.press('Escape');
      await expect(list(page)).toBeHidden();
    }
    await page.goto('/preferences');
    await expect(page.getByRole('switch', { name: 'Single keys' })).toBeVisible();
    await noSeriousFinding(page);
  });
}
