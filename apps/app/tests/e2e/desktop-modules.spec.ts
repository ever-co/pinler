// SPDX-License-Identifier: Apache-2.0
// The gate of a local installation: its owner comes in by the launch address and switches the example module `words`
// off and on. Runs against the stand-in, and against a real server with `playwright.desktop.config.ts`.
import type { Page } from '@playwright/test';
import { expect, test } from './desktop.ts';
import { openFootMenu } from './menu.ts';

const sections = (page: Page) => page.getByRole('navigation', { name: 'Settings' });

test('the owner of a local installation switches the example module off and on', async ({ page, launch }) => {
  // Five pages one after the other: on a busy computer WebKit needs more than the usual time for them.
  test.slow();
  await launch();
  await expect(page).toHaveURL('/');
  await (await openFootMenu(page)).getByRole('link', { name: 'Settings' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Settings');
  await sections(page).getByRole('link', { name: 'Modules and plugins' }).click();
  await expect(page).toHaveURL('/settings/modules');
  const words = page.getByRole('switch', { name: 'Words' });
  await expect(words).toBeChecked();
  await expect(sections(page).getByRole('link', { name: 'Words' })).toBeVisible();

  await words.focus();
  await page.keyboard.press('Space');
  await expect(words).not.toBeChecked();
  await expect(words).toBeFocused();
  await expect(sections(page).getByRole('link', { name: 'Words' })).toHaveCount(0);
  await expect(sections(page).getByRole('link', { name: 'Modules and plugins' })).toBeVisible();
  const refusal = await page.request.get('/api/v1/words');
  expect([refusal.status(), (await refusal.json()).code]).toEqual([403, 'module_off']);
  await page.goto('/settings/words');
  await expect(page.getByRole('heading', { name: 'This page is switched off' })).toBeVisible();

  await page.goto('/settings/modules');
  await words.click();
  await expect(words).toBeChecked();
  await expect(sections(page).getByRole('link', { name: 'Words' })).toBeVisible();
  expect((await page.request.get('/api/v1/words')).status()).toBe(200);
  await sections(page).getByRole('link', { name: 'Words' }).click();
  await expect(page.getByRole('region', { name: 'Words' })).toBeVisible();
});
