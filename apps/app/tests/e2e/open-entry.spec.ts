// SPDX-License-Identifier: Apache-2.0
// A person sees in the menu, and in the row of tabs, where they are. The router marks the link of the exact address by
// itself, and takes that mark away once the address changes. Ours holds for every page below the link too.
import { expect, test } from './browser.ts';
import { expectOpenPage, openPage } from './menu.ts';

const project = '/projects/harbor-cafe';

test('the open entry of the menu stays marked while a person goes through its pages', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/alerts`);
  await openPage(page, 'audit-history');
  await expectOpenPage(page, 'audit-history');
  const tabs = page.getByRole('navigation', { name: 'Site health, pages' });
  await tabs.getByRole('link', { name: 'Issues' }).click();
  await expect(page).toHaveURL(`${project}/audit-history/issues`);
  await expectOpenPage(page, 'audit-history');
  await openPage(page, 'alerts');
  await expectOpenPage(page, 'alerts');
});

test('the open tab stays marked on a page below it', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/submissions/profile`);
  const tabs = page.getByRole('navigation', { name: 'Submissions, pages' });
  await tabs.getByRole('link').first().click();
  await expect(page).toHaveURL(`${project}/submissions`);
  await page.getByRole('main').locator(`a[href^="${project}/submissions/entries/"]`).first().click();
  await expect(page).toHaveURL(new RegExp(`${project}/submissions/entries/`));
  await expect(tabs.locator('[aria-current="page"]')).toHaveCount(1);
  await expect(tabs.getByRole('link').first()).toHaveAttribute('aria-current', 'page');
});
