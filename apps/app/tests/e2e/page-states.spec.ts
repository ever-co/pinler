// SPDX-License-Identifier: Apache-2.0
// The eight states a page can be in instead of full: in the gallery all of them, and in the frame the three it says
// itself. Each has its sentence, one button at most, and its name in `data-state`.
import type { PageStateName } from '@ever-pinler/kit-ui';
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { menuButton, openMenu, projectMenu } from './menu.ts';

const stateOf = (page: Page, state: PageStateName) => page.locator(`[data-state="${state}"]`);
const sizes = [{ width: 1440, height: 900 }, { width: 375, height: 812 }];

const shown: readonly { state: PageStateName; title: string; says: string; button?: string }[] = [
  { state: 'nothing_yet', title: 'No reports yet', says: 'A report gathers the figures of a period', button: 'New report' },
  { state: 'not_set_up', title: 'No search account is connected', says: 'works without it', button: 'Connect an account' },
  { state: 'off_project', title: 'Submissions are off in this project', says: 'What it saved is kept.', button: 'Turn on' },
  { state: 'off_workspace', title: 'This page is switched off', says: 'An owner of the workspace', button: 'Open Settings' },
  { state: 'not_your_role', title: 'Only owners see this page', says: 'Your role in this workspace is viewer.' },
  { state: 'not_installed', title: 'This installation runs without Mentions', says: 'Whoever runs this installation can add it.' },
  { state: 'nothing_found', title: 'No query contains “oyster”', says: 'looked at 412 queries', button: 'Clear the search' },
  { state: 'failed', title: 'The queries could not be read', says: 'tries again in five minutes', button: 'Try again' },
];

test('each state says why, and offers one thing to do at most', async ({ page, openAs }) => {
  await openAs('key', '/kit/parts');
  for (const { state, title, says, button } of shown) {
    const place = stateOf(page, state);
    await expect(place.getByRole('heading', { level: 2 })).toHaveText(title);
    await expect(place).toContainText(says);
    await expect(place.getByRole('button')).toHaveText(button ? [button] : []);
  }
  await expect(page.getByRole('alert').and(stateOf(page, 'failed'))).toBeVisible();
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in the states in ${colorScheme}, wide and on a phone`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('key', '/kit/parts');
    for (const size of sizes) {
      await page.setViewportSize(size);
      await expect(stateOf(page, 'failed')).toBeVisible();
      await noSeriousFinding(page);
    }
  });
}

test('a page that is off keeps the frame around it and leads an owner to the switch', async ({ page, openAs }) => {
  await openAs('left-out', '/projects/harbor-cafe/alerts');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alerts');
  await expect(page.getByRole('navigation', { name: 'Project navigation' })).toBeVisible();
  const place = stateOf(page, 'off_workspace');
  await expect(place.getByRole('heading')).toHaveText('This page is switched off');
  await place.getByRole('link', { name: 'Open Settings' }).click();
  await expect(page).toHaveURL('/settings');
  await expect(page.getByRole('switch', { name: 'Alerts' })).not.toBeChecked();
});

test('a page this installation is without names what is missing, and its setting to whoever runs it', async ({ page, openAs }) => {
  await openAs('left-out', '/projects/harbor-cafe/briefs');
  const place = stateOf(page, 'not_installed');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Briefs');
  await expect(place.getByRole('heading')).toHaveText('This installation runs without Briefs');
  await expect(place).toContainText('The setting PINLER_MODULES leaves it out.');
  await expect(place.getByRole('link')).toHaveCount(0);
  // A page deep in a part names the part, not itself.
  await page.goto('/projects/harbor-cafe/audit-history/issues');
  await expect(place.getByRole('heading')).toHaveText('This installation runs without Site health');
});

test('a page for owners says so to a viewer', async ({ page, openAs }) => {
  await openAs('invited', '/settings/workspace');
  const place = stateOf(page, 'not_your_role');
  await expect(place.getByRole('heading')).toHaveText('Only owners see this page');
  await expect(place).toContainText('Your role in this workspace is viewer.');
  await expect(place.getByRole('link')).toHaveCount(0);
});

test('on a phone the button of the menu names the area of a page that is off', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('left-out', '/projects/harbor-cafe/alerts');
  await expect(menuButton(page)).toHaveAccessibleName('Menu: Alerts');
  await openMenu(page);
  await expect(projectMenu(page).getByRole('link')).toHaveText(['Home']);
  await projectMenu(page).getByRole('link', { name: 'Home' }).click();
  await expect(page).toHaveURL('/projects/harbor-cafe/overview');
  await expect(menuButton(page)).toHaveAccessibleName('Menu: Home');
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in the frame around a state in ${colorScheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('left-out', '/projects/harbor-cafe/alerts');
    for (const size of sizes) {
      await page.setViewportSize(size);
      await expect(stateOf(page, 'off_workspace')).toBeVisible();
      await noSeriousFinding(page);
    }
  });
}
