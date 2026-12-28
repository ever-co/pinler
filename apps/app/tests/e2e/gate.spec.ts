// SPDX-License-Identifier: Apache-2.0
// The way of the one owner of a local installation: in through a one-time address, along the menu the server names, to
// the page of one module and back when that module is switched off. Each test leaves a video and a trace.
import type { PageStateName } from '@ever-pinler/kit-ui';
import type { Page } from '@playwright/test';
import { expect, test } from './browser.ts';
import { expectPages, openFootMenu, openPage } from './menu.ts';

test.use({ trace: 'on' });

const phone = { width: 375, height: 812 };
const heading = (page: Page) => page.getByRole('heading', { level: 1 });
const stateOf = (page: Page, state: PageStateName) => page.locator(`[data-state="${state}"]`);

/** Switches a module off at the server, as an owner in another window does. */
async function switchOff(page: Page, module: string) {
  const answer = await page.request.put('/stand-in/modules', { data: { off: module } });
  expect(answer.ok()).toBe(true);
}

function countBootReads(page: Page): () => number {
  let count = 0;
  page.on('request', (request) => {
    if (request.url().endsWith('/api/boot')) count += 1;
  });
  return () => count;
}

test('the owner comes in through the one-time address, once, and stays after a reload', async ({ page, openAs, context }) => {
  await openAs('launch', '/launch');
  await expect(page).toHaveURL('/');
  await expect(heading(page)).toHaveText('Overview');
  await page.reload();
  await expect(heading(page)).toHaveText('Overview');
  // Nobody else could sign in here, and nobody has an account.
  const menu = await openFootMenu(page);
  await expect(menu.getByRole('link')).toHaveText(['All projects', 'Workspace providers', 'Settings', 'Preferences', 'Download source code']);
  await expect(menu.getByRole('button')).toHaveText(['Keyboard shortcuts']);
  await page.goto('/account/team');
  await expect(page).toHaveURL('/');
  await page.goto('/settings/workspace');
  await expect(page.getByRole('navigation', { name: 'Settings' }).locator('[aria-current="page"]')).toHaveText('Workspace');
  expect(await context.storageState()).toMatchObject({ origins: [] });
});

test('without a session the page says how to get in', async ({ page, openAs }) => {
  await openAs('launch', '/projects/green-bikes/runs/run-7');
  await expect(heading(page)).toHaveText('Open your workspace from Ever Pinler');
  await expect(page.getByLabel('Command')).toHaveValue('ever-pinler-server open');
  await expect(page.getByRole('button', { name: 'Copy command' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Continue' })).toHaveCount(0);
});

test('the menu has what the server names, in the order people know', async ({ page, openAs }) => {
  await openAs('few-modules', '/launch');
  await expectPages(page, ['overview', 'alerts', 'audit-history']);
  await expect(page.getByRole('link', { name: 'New research' })).toHaveCount(0);
  await (await openFootMenu(page)).getByRole('link', { name: 'Settings' }).click();
  const settings = page.getByRole('navigation', { name: 'Settings' });
  await expect(settings.getByRole('link')).toContainText(['Modules and plugins', 'Workspace', 'Words']);
  await page.goto('/projects/green-bikes/briefs');
  await expect(heading(page)).toHaveText('Briefs');
  await expect(stateOf(page, 'off_workspace')).toContainText('This page is switched off');
  await openPage(page, 'overview');
  await expect(heading(page)).toHaveText('Overview');
});

test('the page of a module shows what the module keeps and adds to it', async ({ page, openAs }) => {
  await openAs('launch', '/launch');
  await (await openFootMenu(page)).getByRole('link', { name: 'Settings' }).click();
  await page.getByRole('link', { name: 'Words' }).click();
  await expect(page).toHaveURL('/settings/words');
  const words = page.getByRole('region', { name: 'Words' });
  await expect(words.getByRole('heading', { level: 3 })).toHaveText('No words yet');
  const field = words.getByLabel('New word');
  for (const word of ['Lighthouse', 'Harbour']) {
    await field.fill(word);
    await field.press('Enter');
    await expect(words.getByRole('listitem').filter({ hasText: word })).toBeVisible();
    await expect(field).toHaveValue('');
  }
  await page.reload();
  await expect(words.getByRole('listitem')).toHaveText(['Lighthouse', 'Harbour']);
});

test('a module that is switched off leaves the menu, and its page says why', async ({ page, openAs }) => {
  await openAs('launch', '/launch');
  await (await openFootMenu(page)).getByRole('link', { name: 'Settings' }).click();
  await page.getByRole('link', { name: 'Words' }).click();
  const field = page.getByLabel('New word');
  await field.fill('Lighthouse');
  await switchOff(page, 'words');
  await field.press('Enter');
  await expect(stateOf(page, 'off_workspace')).toContainText('This page is switched off');
  await expect(stateOf(page, 'off_workspace')).toContainText('An owner of the workspace can switch its module on in Settings.');
  const settings = page.getByRole('navigation', { name: 'Settings' });
  await expect(settings.getByRole('link')).toContainText(['Modules and plugins', 'Workspace']);
  await expect(settings.getByRole('link', { name: 'Words' })).toHaveCount(0);
});

test('a module that refuses while the server still names it shows its answer, and the server is asked once', async ({ page, openAs }) => {
  const bootReads = countBootReads(page);
  await openAs('module-refuses', '/settings/words');
  await expect(page.getByRole('alert')).toHaveText(/This module is switched off here\. An owner can switch it on in Settings\./);
  await page.waitForTimeout(1_000);
  expect(bootReads()).toBe(2);
});

test('what the operator left out is not called switched off', async ({ page, openAs }) => {
  await openAs('left-out', '/projects/harbor-cafe/alerts');
  await expect(stateOf(page, 'off_workspace')).toContainText('This page is switched off');
  await page.goto('/projects/harbor-cafe/briefs');
  await expect(stateOf(page, 'not_installed')).toContainText('This installation runs without Briefs');
  await page.goto('/settings/words');
  await expect(stateOf(page, 'not_installed')).toContainText('This installation runs without Words');
  await page.goto('/settings/nothing');
  await expect(page.getByRole('heading', { level: 3, name: 'Page not found' })).toBeVisible();
  await page.goto('/settings/modules');
  await expect(page.getByRole('switch', { name: 'Alerts' })).not.toBeChecked();
  await expect(page.getByRole('switch', { name: 'Content' })).toHaveCount(0);
});

test('a person who is not signed in reads nothing about what is switched off', async ({ page, openAs }) => {
  await openAs('nobody', '/fixture/switched');
  await switchOff(page, 'fixture');
  await page.goto('/fixture/switched');
  await expect(heading(page)).toHaveText('Page not found');
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`on a phone and wide, in ${colorScheme}, nothing scrolls sideways`, async ({ page, openAs, problems }, testInfo) => {
    await page.emulateMedia({ colorScheme });
    const shoot = async (name: string) => {
      for (const size of [{ width: 1440, height: 900 }, phone]) {
        await page.setViewportSize(size);
        const width = await page.evaluate(() => document.documentElement.scrollWidth);
        expect(width).toBeLessThanOrEqual(size.width);
        const path = testInfo.outputPath(`${name}-${colorScheme}-${size.width}.png`);
        const before = problems.length;
        await page.screenshot({ path, fullPage: true });
        // In WebKit the test tool adds an empty style for each picture, and the content policy of the server refuses it.
        problems.splice(before);
      }
    };
    await openAs('launch', '/');
    await expect(heading(page)).toHaveText('Open your workspace from Ever Pinler');
    await shoot('launch');
    await page.goto('/launch');
    await page.goto('/settings/words');
    await page.getByLabel('New word').fill('Lighthouse');
    await page.getByRole('button', { name: 'Add word' }).click();
    await expect(page.getByRole('listitem').filter({ hasText: 'Lighthouse' })).toBeVisible();
    await shoot('words');
    await switchOff(page, 'words');
    await page.reload();
    await expect(page.getByText('This page is switched off')).toBeVisible();
    await shoot('words-off');
    await switchOff(page, 'content');
    await page.goto('/projects/green-bikes/content');
    await expect(stateOf(page, 'off_workspace')).toBeVisible();
    await shoot('page-off');
  });
}
