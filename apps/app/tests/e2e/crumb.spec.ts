// SPDX-License-Identifier: Apache-2.0
// The line above a page leads to its project, its area and the page itself, and an area has its own button beside the
// heading. The titles come from the stored list, so a page keeps the one people know.
import type { Page } from '@playwright/test';
import { pagesOfToday } from '../pages-of-today.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { menuButton } from './menu.ts';

const project = '/projects/harbor-cafe';

/** Pages of six areas: the area, where its link leads, and the page unless the area opens with it. */
const places = [
  { at: '/overview', area: 'Home', start: '/overview' },
  { at: '/actions', area: 'Home', start: '/overview', name: 'Action plan' },
  { at: '/research', area: 'Research', start: '/research' },
  { at: '/runs', area: 'Research', start: '/research', name: 'Run history' },
  { at: '/alerts', area: 'Alerts', start: '/alerts' },
  { at: '/site-data/next', area: 'Search and visits', start: '/site-data', name: 'What to do next' },
  { at: '/audit-history', area: 'Site health', start: '/audit-history' },
  { at: '/audit-history/issues', area: 'Site health', start: '/audit-history', name: 'Issues' },
  { at: '/audit-history/pages/18', area: 'Site health', start: '/audit-history', name: 'One page' },
  { at: '/toolbox/settings', area: 'Toolbox', start: '/toolbox', name: 'Budget and people search' },
];

const lineOf = (page: Page) => page.getByRole('navigation', { name: 'Where you are' });
const titleOf = (page: Page) => page.getByRole('heading', { level: 1 });

function storedTitle(at: string): string {
  const [, title = ''] = pagesOfToday.find(([address]) => new RegExp(`^${address.replace(/:\w+/g, '[^/]+')}$`).test(project + at)) ?? [];
  return title;
}

for (const { at, area, start, name } of places) {
  test(`the line above ${at} leads to ${name ? `${area} and ${name}` : area}`, async ({ page, openAs }) => {
    await openAs('all-modules', project + at);
    await expect(titleOf(page)).toHaveText(storedTitle(at));
    const links = lineOf(page).getByRole('link');
    const steps = [
      { href: '/', name: 'Open your workspace' },
      { href: `${project}/overview`, name: 'Harbor Cafe' },
      { href: project + start, name: area },
      ...(name ? [{ href: project + at, name }] : []),
    ];
    await expect(links).toHaveCount(steps.length);
    for (const [place, step] of steps.entries()) {
      await expect(links.nth(place)).toHaveAccessibleName(step.name);
      await expect(links.nth(place)).toHaveAttribute('href', step.href);
    }
    await expect(lineOf(page).locator('[aria-current="page"]')).toHaveText(name ?? area);
    const hasButton = at !== '/research' && ['Home', 'Research'].includes(area);
    await expect(page.locator('.page-heading').getByRole('link')).toHaveText(hasButton ? ['New research'] : []);
  });
}

test('each link of the line opens what it names', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/audit-history/issues`);
  await lineOf(page).getByRole('link', { name: 'Site health' }).click();
  await expect(page).toHaveURL(`${project}/audit-history`);
  await expect(titleOf(page)).toHaveText('Audit history');
  await lineOf(page).getByRole('link', { name: 'Harbor Cafe' }).click();
  await expect(page).toHaveURL(`${project}/overview`);
  await expect(titleOf(page)).toHaveText('Overview');
  await lineOf(page).getByRole('link', { name: 'Open your workspace' }).click();
  await expect(page).toHaveURL('/');
});

test('on less room the line leaves out the project, and on a narrow screen the menu names the area', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openAs('all-modules', `${project}/audit-history/issues`);
  const shown = () => lineOf(page).getByRole('link').evaluateAll((links) => links.filter((link) => link.checkVisibility()).map((link) => link.textContent));
  await expect.poll(shown).toEqual(['', 'Harbor Cafe', 'Site health', 'Issues']);
  await page.setViewportSize({ width: 1024, height: 900 });
  await expect.poll(shown).toEqual(['Site health', 'Issues']);
  await page.setViewportSize({ width: 375, height: 812 });
  await expect(lineOf(page)).toHaveCount(0);
  await expect(menuButton(page)).toHaveAccessibleName('Menu: Site health');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(375);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in the line in ${colorScheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('all-modules', `${project}/audit-history/issues`);
    await expect(lineOf(page).getByRole('link', { name: 'Site health' })).toBeVisible();
    await noSeriousFinding(page);
  });
}
