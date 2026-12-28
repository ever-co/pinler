// SPDX-License-Identifier: Apache-2.0
// The menu of this app: one entry per area, in groups, and the pages of an area as tabs. The old app has one entry per
// page, and `frame-navigation.spec.ts` and `frame-narrow.spec.ts` hold for it alone.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { expectOpenPage, footButton, openPage, type ProjectPage, projectMenu, projectPages } from './menu.ts';

const project = '/projects/harbor-cafe';

const groups = [
  { name: undefined, areas: ['Home', 'Alerts', 'Reports'] },
  { name: 'Research', areas: ['Research', 'AI answers', 'Search and visits', 'Site health'] },
  { name: 'Reach', areas: ['Content', 'Mentions', 'Submissions', 'Press'] },
  { name: 'Tools and set-up', areas: ['Connections', 'Toolbox'] },
] as const;
const areas = groups.flatMap((group): readonly string[] => group.areas);

const groupButton = (page: Page, name: string) => projectMenu(page).getByRole('button', { name });
const sideways = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

test('the areas stand in their groups, and what is set up once is folded', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/overview`);
  await expect(projectMenu(page).locator('ul a')).toHaveText(areas);
  for (const { name, areas: own } of groups) {
    if (name) await expect(projectMenu(page).locator(`ul[aria-label="${name}"] a`)).toHaveText([...own]);
  }
  const setup = groupButton(page, 'Tools and set-up');
  await expect(setup).toHaveAttribute('aria-expanded', 'false');
  await expect(setup).toHaveText('Tools and set-up2 entries');
  await expect(projectMenu(page).getByRole('link', { name: 'Toolbox' })).toBeHidden();
  // Every area stands on one screen, so nobody has to scroll to know what there is.
  await expect(setup).toBeInViewport({ ratio: 1 });
});

/** Every entry the menu of today has. A project that exists loses none of them. */
for (const [part, sections] of [
  ['the first half', projectPages.slice(0, 10)],
  ['the second half', projectPages.slice(10)],
] as const satisfies readonly (readonly [string, readonly ProjectPage[]])[]) {
  test(`each page the menu had is reached from the menu with a tab at most, ${part}`, async ({ page, openAs }) => {
    test.slow();
    await openAs('all-modules', `${project}/overview`);
    for (const section of sections) {
      await openPage(page, section);
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
      await expectOpenPage(page, section);
    }
  });
}

test('the pages of two features stand in one row of tabs', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/runs`);
  const tabs = page.getByRole('navigation', { name: 'Research, pages' });
  await expect(tabs.getByRole('link')).toHaveText(['New research', 'Run history', 'Briefs', 'Watchlist', 'Schedules', 'Saved views']);
  await expect(tabs.locator('[aria-current="page"]')).toHaveText('Run history');
  await tabs.getByRole('link', { name: 'Saved views' }).click();
  await expect(page).toHaveURL(`${project}/saved-views`);
  await expect(tabs.locator('[aria-current="page"]')).toHaveText('Saved views');
  await expectOpenPage(page, 'research');
});

test('a group folds with the keyboard, and stays folded after a reload', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/overview`);
  const research = groupButton(page, 'Research');
  await expect(research).toHaveAttribute('aria-expanded', 'true');
  await research.focus();
  await page.keyboard.press('Enter');
  await expect(research).toHaveAttribute('aria-expanded', 'false');
  await expect(research).toContainText('4 entries');
  await expect(projectMenu(page).getByRole('link', { name: 'Site health' })).toBeHidden();
  await page.reload();
  await expect(research).toHaveAttribute('aria-expanded', 'false');
  await research.press(' ');
  await expect(projectMenu(page).getByRole('link', { name: 'Site health' })).toBeVisible();
});

test('the group of the open page is open and cannot be folded', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/toolbox`);
  await expect(projectMenu(page).getByRole('link', { name: 'Toolbox' })).toBeVisible();
  await expectOpenPage(page, 'toolbox');
  await expect(groupButton(page, 'Tools and set-up')).toHaveCount(0);
  await openPage(page, 'overview');
  await expect(groupButton(page, 'Tools and set-up')).toHaveAttribute('aria-expanded', 'false');
});

test('a low window scrolls the menu to the open entry, and the page stays where it is', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 1440, height: 420 });
  await openAs('all-modules', `${project}/toolbox`);
  const entry = projectMenu(page).getByRole('link', { name: 'Toolbox' });
  await expect(entry).toBeInViewport({ ratio: 0.99 });
  // The menu at the foot stays in sight, below the entry and not over it.
  const [entryBox, footBox] = [await entry.boundingBox(), await footButton(page).boundingBox()];
  expect((entryBox?.y ?? 0) + (entryBox?.height ?? 0)).toBeLessThanOrEqual(footBox?.y ?? 0);
  expect(await page.evaluate(() => document.documentElement.scrollTop)).toBe(0);
});

test('a short menu starts open', async ({ page, openAs }) => {
  await openAs('toolbox', project);
  await expect(projectMenu(page)).toBeVisible();
  await expect(projectMenu(page).locator('button[aria-expanded="false"]').filter({ hasText: 'entries' })).toHaveCount(0);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in the menu beside the page in ${colorScheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('all-modules', `${project}/alerts`);
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(projectMenu(page)).toBeVisible();
    await expect.poll(() => sideways(page)).toBe(0);
    await noSeriousFinding(page);
  });
}
