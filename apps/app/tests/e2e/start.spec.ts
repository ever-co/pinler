// SPDX-License-Identifier: Apache-2.0
// Starting without an account: the page the website opens with a request, the workspace it makes, the banner above that
// workspace, and what a person reads where there is no such start.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { openFootMenu } from './menu.ts';

const request = 'How is shop.example.com cited in AI answers about bicycles?';
const startWith = (text: string) => `/start#prompt=${encodeURIComponent(text)}`;
const panel = (page: Page) => page.locator('.login-form');
const banner = (page: Page) => page.getByRole('region', { name: 'Account' });
const chat = (page: Page) => page.getByRole('complementary', { name: 'Ever SI', exact: true });

test('a person starts from a request without an account, and Ever SI is asked it', async ({ page, openAs }) => {
  await openAs('start-door', startWith(request));
  await expect(page).toHaveURL('/projects/shop-example-com/si');
  await expect(chat(page).getByText(request)).toBeVisible();
  await expect(banner(page)).toHaveText(
    /You’re working without an account\. This workspace is kept for 7 more days\. Sign up to keep it, connect providers and schedule research\./,
  );
  await expect((await openFootMenu(page)).getByRole('button', { name: 'Disconnect' })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.getByLabel('Project', { exact: true })).toHaveValue('shop-example-com');

  // The workspace is still there after a reload, and the request is asked once.
  await page.reload();
  await expect(banner(page)).toBeVisible();
  await expect(chat(page).getByText(request)).toHaveCount(0);
});

test('a second request about the same site waits in the project that is there', async ({ page, openAs }) => {
  await openAs('start-door', startWith(request));
  await expect(page).toHaveURL('/projects/shop-example-com/si');
  await expect(chat(page).getByText(request)).toBeVisible();
  const again = 'Now check www.shop.example.com again';
  await page.goto(startWith(again));
  await expect(page).toHaveURL('/projects/shop-example-com/si');
  await expect(chat(page).getByRole('textbox', { name: 'Research question' })).toHaveValue(again);
  await expect(chat(page).getByRole('list', { name: 'What Ever SI did' })).toHaveCount(0);
  const projects = page.getByLabel('Project', { exact: true }).locator('option');
  await expect(projects).toHaveText(['Select project', 'shop.example.com']);
});

test('a request that names no site waits in the form of a new project', async ({ page, openAs }) => {
  const open = 'Why do answers ignore my pricing page?';
  await openAs('start-door', startWith(open));
  await expect(page).toHaveURL('/projects/new');
  await expect(page.getByText(`Your request: ${open}`)).toBeVisible();
  await expect(banner(page)).toBeVisible();
  await page.getByLabel('Project name').fill('Shop');
  await page.getByLabel('Site domain').fill('shop.example.com');
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page).toHaveURL('/projects/shop-example-com/si');
  await expect(chat(page).getByText(open)).toBeVisible();
});

test('the form of the website without scripts sends the request in the query', async ({ page, openAs }) => {
  await openAs('start-door', `/start?prompt=${encodeURIComponent(request).replaceAll('%20', '+')}`);
  await expect(page).toHaveURL('/projects/shop-example-com/si');
  await expect(chat(page).getByText(request)).toBeVisible();
});

test('a link opened by a signed-in person never adds a project', async ({ page, openAs }) => {
  await openAs('account', startWith(request));
  await expect(page).toHaveURL('/projects/new');
  await expect(page.getByText(`Your request: ${request}`)).toBeVisible();
  await expect(page.getByLabel('Site domain')).toHaveValue('shop.example.com');
  await expect(page.getByLabel('Project', { exact: true }).locator('option')).not.toContainText(['shop.example.com']);
  await expect(banner(page)).toHaveCount(0);
});

test('a start that stumbles says so, and a reload still has the request', async ({ page, openAs }) => {
  await openAs('start-stumbles', startWith(request));
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Your request');
  await expect(page.locator('.login-intro')).toContainText(request);
  await expect(page).toHaveURL('/start');
  await expect(panel(page).getByRole('alert')).toHaveText('Your workspace could not be opened. Try again in a moment.');
  await expect(panel(page).getByRole('link', { name: 'Sign in' })).toHaveAttribute('href', '/account/sign-in?provider=ever-id');
  // The request left the address, and a reload still has it.
  await page.reload();
  await expect(page).toHaveURL('/projects/shop-example-com/si');
  await expect(chat(page).getByText(request)).toBeVisible();
});

test('a full network is told in the words of the server, and may try again', async ({ page, openAs }) => {
  await openAs('start-full', '/start');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Open Marketing Platform');
  await expect(panel(page).getByRole('alert')).toHaveText(
    'Too many new workspaces from this network. Sign in, or try again later.',
  );
  await expect(panel(page)).toContainText('By using this workspace you agree to the Terms and acknowledge the Privacy Policy.');
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(page).toHaveURL('/');
  await expect(banner(page)).toBeVisible();
});

test('an installation for accounts only says so and leads to them', async ({ page, openAs }) => {
  await openAs('passwords', startWith(request));
  await expect(panel(page).getByRole('heading')).toHaveText('Sign in to continue');
  await expect(panel(page)).toContainText('This installation opens workspaces for signed-in accounts only.');
  await expect(panel(page).getByRole('link', { name: 'Sign in' })).toBeVisible();
  await panel(page).getByRole('link', { name: 'Create an account' }).click();
  await expect(page.locator('#login-heading')).toHaveText('Create an account');
});

test('the front door offers the start only where it is open', async ({ page, openAs }) => {
  await openAs('start-door');
  await expect(panel(page)).toContainText('Sign up later to keep your work.');
  await page.getByRole('link', { name: 'Start without an account' }).click();
  await expect(page).toHaveURL('/');
  await expect(banner(page)).toBeVisible();
});

test('the front door offers no start where accounts are needed', async ({ page, openAs }) => {
  const answered = page.waitForResponse('**/api/auth/anonymous');
  await openAs('passwords');
  await answered;
  await expect(page.locator('#login-heading')).toHaveText('Sign in to your workspace');
  await expect(page.getByRole('link', { name: 'Start without an account' })).toHaveCount(0);
});

test('the banner counts the days, and leads to the forms that keep the workspace', async ({ page, openAs }) => {
  // The workspace of this scene ends on 2 January 2027 at 10:00.
  await page.clock.setFixedTime(new Date('2026-12-28T12:00:00Z'));
  await openAs('visitor', '/projects/harbor-cafe/alerts');
  await expect(banner(page)).toContainText(
    'This workspace is kept for 5 more days. Sign up to keep it, connect providers and schedule research.',
  );
  await page.clock.setFixedTime(new Date('2027-01-02T09:20:00Z'));
  await page.reload();
  await expect(banner(page)).toContainText(
    'This workspace is kept until tomorrow. Sign up to keep it, connect providers and schedule research.',
  );
  await expect(banner(page).getByRole('link', { name: 'Sign in' })).toHaveAttribute('href', '/account/sign-in?provider=ever-id');
  await banner(page).getByRole('link', { name: 'Sign up' }).click();
  await expect(page).toHaveURL('/account/sign-in?mode=signup');
  await expect(page.locator('#login-heading')).toBeVisible();
  await expect(page.locator('.sidebar')).toHaveCount(0);
});

for (const scheme of ['light', 'dark'] as const) {
  test(`the start page reads well, ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('start-full', startWith(request));
    await expect(panel(page).getByRole('alert')).toBeVisible();
    await noSeriousFinding(page);
  });

  test(`the banner reads well, ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('visitor', '/projects/harbor-cafe/alerts');
    await expect(banner(page)).toBeVisible();
    await noSeriousFinding(page);
  });
}
