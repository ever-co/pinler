// SPDX-License-Identifier: Apache-2.0
// The chosen workspace is one for all tabs of a browser. A page that was open before the choice neither reads nor changes
// the other workspace, and says so before somebody loses what they typed.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { expectWorkspace, openPage, workspaceChoice } from './menu.ts';

const notice = (page: Page) => page.getByRole('alert').filter({ hasText: 'Nothing you change on this page is saved.' });

/** Another tab of the same browser goes on in the workspace of Mara. */
async function chooseElsewhere(page: Page) {
  const other = await page.context().newPage();
  await other.goto('/projects/new');
  await (await workspaceChoice(other)).selectOption('Mara Lind’s workspace');
  await expect(other).toHaveURL('/');
  await expectWorkspace(other, 'user:mara');
  await other.close();
}

async function fillIn(page: Page) {
  await page.getByLabel('Project name').fill('Night Market');
  await page.getByLabel('Site domain').fill('night-market.example.com');
}

test('a form that was open before the choice of another tab saves nothing and keeps what was typed', async ({ page, openAs }) => {
  await openAs('two-workspaces', '/projects/new');
  await fillIn(page);
  await expect(notice(page)).toHaveCount(0);
  await chooseElsewhere(page);
  const refused = page.waitForResponse((answer) => answer.request().method() === 'POST' && answer.url().endsWith('/api/v1/projects'));
  await page.getByRole('button', { name: 'Create project' }).click();
  expect((await refused).status()).toBe(409);
  await expect(notice(page)).toBeVisible();
  await expect(page.getByLabel('Project name')).toHaveValue('Night Market');
  await expectWorkspace(page, 'user:own', 'the page does not slip into the other workspace');

  await notice(page).getByRole('button', { name: 'Load the page again' }).click();
  await expect(notice(page)).toHaveCount(0);
  await expectWorkspace(page, 'user:mara');
  await fillIn(page);
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page).toHaveURL(/\/projects\/night-market-example-com\//);
});

test('the page goes on when the other tab comes back to its workspace', async ({ page, openAs }) => {
  await openAs('two-workspaces', '/projects/new');
  await fillIn(page);
  await chooseElsewhere(page);
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(notice(page)).toBeVisible();
  const other = await page.context().newPage();
  await other.goto('/projects/new');
  await (await workspaceChoice(other)).selectOption('user:own');
  await expect(other).toHaveURL('/');
  await other.close();
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page).toHaveURL(/\/projects\/night-market-example-com\//);
  await expect(notice(page)).toHaveCount(0);
});

test('a page that only reads says it too', async ({ page, openAs }) => {
  await openAs('two-workspaces', '/projects/harbor-cafe/overview');
  await chooseElsewhere(page);
  await openPage(page, 'alerts');
  await expect(notice(page)).toBeVisible();
});

test('somebody who is out of the workspace is brought to their own', async ({ page, openAs }) => {
  await openAs('two-workspaces', '/projects/new');
  await fillIn(page);
  const refusal = { status: 403, code: 'not_a_member', message: 'You are not a member of this workspace.' };
  await page.route('**/api/v1/projects', (route) => {
    if (route.request().method() !== 'POST') return route.continue();
    return route.fulfill({ status: 403, json: refusal });
  });
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page).toHaveURL('/');
  await expectWorkspace(page, 'user:own');
});

for (const scheme of ['light', 'dark'] as const) {
  for (const width of [1440, 375]) {
    test(`the notice of another workspace reads well at ${width} px, ${scheme}`, async ({ page, openAs }, info) => {
      await page.emulateMedia({ colorScheme: scheme });
      await page.setViewportSize({ width, height: 812 });
      await openAs('two-workspaces', '/projects/new');
      await fillIn(page);
      await chooseElsewhere(page);
      await page.getByRole('button', { name: 'Create project' }).click();
      await expect(notice(page)).toBeInViewport();
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflow, 'nothing runs out of the page').toBeLessThanOrEqual(0);
      await noSeriousFinding(page);
      await page.screenshot({ path: info.outputPath(`other-tab-${scheme}-${width}.png`) });
    });
  }
}
