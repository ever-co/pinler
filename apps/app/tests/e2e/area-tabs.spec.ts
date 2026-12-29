// SPDX-License-Identifier: Apache-2.0
// The frame draws the tabs of an area: one row above all its pages, the open one marked, the rarer ones under "More".
// Each section proves its own names and addresses in its own test.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const project = '/projects/harbor-cafe';
const rowOf = (page: Page) => page.getByRole('navigation', { name: / pages$/ });
const openTab = (page: Page) => rowOf(page).locator('[aria-current="page"]');

test('one row of tabs stands above the pages of an area and stays while a person goes from one to the next', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/site-data`);
  const row = rowOf(page);
  await expect(row).toHaveAccessibleName('Search and visits, pages');
  await expect(row.getByRole('link')).toHaveText(['Search performance', 'What to do next', 'Indexing', 'Visits', 'Social', 'Sources']);
  await expect(openTab(page)).toHaveText('Search performance');
  await row.evaluate((element) => element.setAttribute('data-first', ''));
  await row.getByRole('link', { name: 'Visits' }).click();
  await expect(page).toHaveURL(`${project}/site-data/visits`);
  await expect(openTab(page)).toHaveText('Visits');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Visits');
  await expect(row).toHaveAttribute('data-first');
});

test('"More" holds the rarer pages, and the open one of them stands in the row', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/visibility/prompts`);
  const more = rowOf(page).getByRole('button', { name: 'More' });
  await more.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitem')).toHaveText(['Engines', 'Cost', 'Settings', 'Answer comparisons']);
  await expect(page.getByRole('menuitem', { name: 'Engines' })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('menuitem', { name: 'Cost' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(`${project}/visibility/cost`);
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(openTab(page)).toHaveText('Cost');
  await more.click();
  await expect(page.getByRole('menuitem')).toHaveText(['Engines', 'Settings', 'Answer comparisons']);
  await page.getByRole('menuitem', { name: 'Engines' }).click();
  await expect(openTab(page)).toHaveText('Engines');
});

test('on a phone the row scrolls by itself and shows the open tab', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('all-modules', `${project}/site-data/sources`);
  await expect(openTab(page)).toHaveText('Sources');
  // The last tab ends a fraction of a pixel behind the edge, because its width is no whole number.
  await expect(openTab(page)).toBeInViewport({ ratio: 0.99 });
  await expect(rowOf(page).getByRole('link', { name: 'Search performance' })).not.toBeInViewport({ ratio: 0.99 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(375);
});

/** How far the row fades at each edge, in pixels. */
const fadeOf = (page: Page) =>
  rowOf(page).evaluate((element) => {
    const style = getComputedStyle(element);
    return ['--fade-start', '--fade-end'].map((edge) => Number.parseFloat(style.getPropertyValue(edge)));
  });

test('the first tab is whole, and only the edge that cuts the row fades', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/site-data`);
  await expect(openTab(page)).toHaveText('Search performance');
  await expect.poll(() => fadeOf(page)).toEqual([0, 0]);
  await page.setViewportSize({ width: 375, height: 812 });
  await expect.poll(() => fadeOf(page)).toEqual([0, 32]);
  await rowOf(page).evaluate((element) => element.scrollTo({ left: element.scrollWidth }));
  await expect.poll(() => fadeOf(page)).toEqual([32, 0]);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in ${colorScheme}, wide and on a phone, with "More" closed and open`, async ({ page, openAs }) => {
    test.slow();
    await page.emulateMedia({ colorScheme });
    await openAs('all-modules', `${project}/visibility/engines`);
    for (const size of [{ width: 1440, height: 900 }, { width: 375, height: 812 }]) {
      await page.setViewportSize(size);
      await expect(openTab(page)).toHaveText('Engines');
      await noSeriousFinding(page);
      await rowOf(page).getByRole('button', { name: 'More' }).click();
      await expect(page.getByRole('menuitem', { name: 'Cost' })).toBeVisible();
      await noSeriousFinding(page);
      await page.keyboard.press('Escape');
      await expect(page.getByRole('menu')).toBeHidden();
    }
  });
}
