// SPDX-License-Identifier: Apache-2.0
// The first page of a project, made of the parts that features bring.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const home = '/projects/harbor-cafe/overview';
const blocks = (page: Page) => page.getByRole('main').getByRole('region', { name: /^Block / });
const namesOf = (page: Page) => blocks(page).evaluateAll((found) => found.map((one) => one.getAttribute('aria-label')));

test('the parts of Home stand in their order above the figures, and one with a mistake fails alone', async ({ page, openAs }) => {
  await openAs('home-blocks', home);
  const figures = page.getByRole('region', { name: 'Main measurements' });
  await expect(figures.getByText('Clicks', { exact: true })).toBeVisible();
  await expect(blocks(page)).toHaveCount(4);
  expect(await namesOf(page)).toEqual(['Block start', 'Block steps', 'Block goal', 'Block turns']);
  const failed = page.getByRole('main').getByRole('button', { name: 'Try again' }).first();
  const topOf = async (part: typeof figures) => (await part.boundingBox())?.y ?? 0;
  expect(await topOf(failed)).toBeGreaterThan(await topOf(blocks(page).last()));
  expect(await topOf(figures)).toBeGreaterThan(await topOf(failed));
  await failed.click();
  await expect(blocks(page).last()).toHaveAccessibleName('Block running');
  await noSeriousFinding(page);
});

for (const [scene, reason] of [
  ['no-figures', 'This installation runs without the figures of a project. Whoever runs it can add them.'],
  ['figures-off', 'The figures of a project are switched off here. An owner of the workspace can switch them on in Settings.'],
] as const) {
  test(`${scene}: Home opens without its figures, says why, and keeps the cards of the others`, async ({ page, openAs }) => {
    await openAs(scene, home);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
    await expect(page.getByRole('main').getByText(reason)).toBeVisible();
    await expect(page.getByRole('region', { name: 'Main measurements' })).toHaveCount(0);
    await expect(page.getByRole('main').getByText('A card of Harbor Cafe')).toBeVisible();
    await expect(page.getByRole('region', { name: 'Newest alerts' }).getByRole('listitem')).toHaveCount(4);
    await expect(page.getByRole('navigation', { name: 'Project navigation' }).getByRole('link', { name: 'Home' })).toHaveAttribute(
      'aria-current',
      'page',
    );
  });
}
