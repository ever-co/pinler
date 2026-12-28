// SPDX-License-Identifier: Apache-2.0
// Everyone can use the frame: with a keyboard, with a screen reader, on a phone, in light and in dark.
import type { Page } from '@playwright/test';
import type { Scene } from '../stand-in/state.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { expectOpenPage, openPage } from './menu.ts';

const phone = { width: 375, height: 812 };

async function expectNothingSideways(page: Page) {
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
}

const states: [name: string, scene: Scene, address: string, title: string][] = [
  ['the start', 'key', '/', 'Overview'],
  ['an empty workspace', 'empty', '/', 'Create project'],
  ['a missing project', 'key', '/projects/gone/overview', 'Overview'],
  ['a list that failed', 'list-fails', '/', 'Overview'],
  ['an account page', 'account', '/account/team', 'Team'],
  ['several workspaces', 'invited', '/projects/green-bikes/alerts', 'Alerts'],
  ['settings', 'key', '/settings', 'Settings'],
  ['the forms of a plugin', 'key', '/settings/modules#plugin-mail-server', 'Settings'],
  ['modules for who is no owner', 'invited', '/settings/modules', 'Settings'],
  ['a missing page', 'key', '/nothing', 'Page not found'],
  ['a page that is switched off', 'switched-off', '/fixture/switched', 'A card'],
  ['a local installation without a session', 'launch', '/', 'Open your workspace from Ever Pinler'],
];

for (const scheme of ['light', 'dark'] as const) {
  for (const [name, scene, address, title] of states) {
    test(`${name} passes the scan in ${scheme}, wide and on a phone`, async ({ page, openAs }) => {
      test.slow();
      await page.emulateMedia({ colorScheme: scheme });
      await openAs(scene, address);
      await expect(page.getByRole('heading', { level: 1 })).toHaveText(title);
      await noSeriousFinding(page);
      await page.setViewportSize(phone);
      await expectNothingSideways(page);
      await noSeriousFinding(page);
    });
  }
}

test('the link to the content moves the focus there', async ({ page, openAs }) => {
  await openAs('key');
  const skip = page.getByRole('link', { name: 'Skip to content' });
  await skip.focus();
  await expect(skip).toBeInViewport();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/#content');
});

test('on a phone the menu opens a page and Ever SI covers it', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('key', '/projects/harbor-cafe/alerts');
  await expectOpenPage(page, 'alerts');
  await openPage(page, 'runs');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Run history');
  await page.getByRole('button', { name: 'Ever SI' }).click();
  await expect(page.getByRole('complementary', { name: 'Ever SI' })).toBeVisible();
  await expect(page.getByRole('main')).toBeHidden();
});
