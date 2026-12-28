// SPDX-License-Identifier: Apache-2.0
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { openFootMenu } from './menu.ts';
import { expectSignInScreen, whileStandingIn } from './stand-ins.ts';

test('a person without a session signs in at the address they asked for', async ({ page, openAs }) => {
  const address = '/projects/green-bikes/runs/run-7?from=mail#brief-2';
  await openAs('nobody', address);
  await expectSignInScreen(page);
  await expect(page).toHaveURL(address);
  await whileStandingIn('fixture-sign-in', async () => {
    await page.getByRole('button', { name: 'Continue' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Run evidence');
    await expect(page).toHaveURL(address);
  });
});

test('signing out opens the sign-in screen', async ({ page, openAs }) => {
  await openAs('key', '/projects/green-bikes/alerts');
  await (await openFootMenu(page)).getByRole('button', { name: 'Disconnect' }).click();
  await expectSignInScreen(page);
});

test('a session that ended offers to reconnect', async ({ page, openAs }) => {
  await openAs('ended');
  await expect(page.getByRole('alert')).toContainText('Reconnect to your workspace.');
  await page.getByRole('button', { name: 'Reconnect' }).click();
  await expectSignInScreen(page);
});

test('a person with a key has no account pages', async ({ page, openAs }) => {
  await openAs('key');
  await expect((await openFootMenu(page)).getByRole('link', { name: 'Team' })).toHaveCount(0);
  await page.goto('/account/team');
  await expect(page).toHaveURL('/');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
});

test('a person with an account finds the account pages, which show no project', async ({ page, openAs }) => {
  await openAs('account');
  for (const [address, label] of [['sign-in', 'Sign-in methods'], ['integration-keys', 'Integration keys'], ['team', 'Team']]) {
    await (await openFootMenu(page)).getByRole('link', { name: label }).click();
    await expect(page).toHaveURL(`/account/${address}`);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(label ?? '');
    const menu = await openFootMenu(page);
    await expect(menu.locator('[aria-current="page"]')).toHaveText(label ?? '');
    await page.keyboard.press('Escape');
    await expect(page.locator('.crumb')).toContainText('Account');
    await expect(page.getByLabel('Project', { exact: true })).toHaveValue('');
  }
  await expect(page.getByRole('navigation', { name: 'Project navigation' })).toHaveCount(0);
});

test('a visitor sees the notice, has nothing to disconnect and signs up on the account page', async ({ page, openAs }) => {
  await openAs('visitor');
  await whileStandingIn('fixture-visitor', async () => {
    await expect(page.getByRole('region', { name: 'Account' })).toContainText('This workspace is kept until');
  });
  const menu = await openFootMenu(page);
  await expect(menu.getByRole('button', { name: 'Disconnect' })).toHaveCount(0);
  await expect(menu.getByRole('link', { name: 'Team' })).toHaveCount(0);
  await page.goto('/account/sign-in?mode=signup');
  await expectSignInScreen(page);
});

test('the demo says whose view it is and how to get an own workspace', async ({ page, openAs }) => {
  await openAs('demo');
  const notice = page.getByRole('region', { name: 'Demo workspace' });
  await expect(notice).toContainText(
    'You are the Marketing lead. Every site, answer and report here is invented and is replaced every 6 hours.',
  );
  const own = notice.getByRole('link', { name: 'Create your workspace' });
  await expect(own).toHaveAttribute('href', 'https://app.example.com/account/sign-in?mode=signup');
  await notice.getByRole('button', { name: 'Switch role' }).click();
  await expect(page.locator('.login-form').getByRole('heading', { level: 2 })).toHaveText('Open the demo');
  await expect(notice).toHaveCount(0);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`the notice of the demo passes the scan in ${colorScheme} on a wide page and on a phone`, async ({ page, openAs }, testInfo) => {
    await page.emulateMedia({ colorScheme });
    await openAs('demo');
    await expect(page.getByRole('region', { name: 'Demo workspace' })).toBeVisible();
    for (const size of [{ width: 1440, height: 900 }, { width: 375, height: 812 }]) {
      await page.setViewportSize(size);
      const width = await page.evaluate(() => document.documentElement.scrollWidth);
      expect(width).toBeLessThanOrEqual(size.width);
      await noSeriousFinding(page);
      await page.screenshot({ path: testInfo.outputPath(`demo-${colorScheme}-${size.width}.png`) });
    }
  });
}

test('nobody outside the demo reads its notice', async ({ page, openAs }) => {
  for (const scene of ['key', 'account', 'visitor'] as const) {
    await openAs(scene);
    await expect(page.locator('.sidebar')).toBeVisible();
    await expect(page.getByRole('region', { name: 'Demo workspace' })).toHaveCount(0);
  }
});

test('a person in several workspaces chooses one, and reads that they may only read', async ({ page, openAs }) => {
  await openAs('invited', '/projects/green-bikes/alerts');
  const choice = (await openFootMenu(page)).getByLabel('Workspace', { exact: true });
  await expect(choice).toHaveValue('user:mara');
  await expect(choice.locator('option')).toHaveText(['Your workspace', 'Mara Lind’s workspace', 'lab']);
  await expect(choice).toHaveAccessibleDescription('You can read this workspace but not change it.');
  await choice.selectOption('Your workspace');
  await expect(page).toHaveURL('/');
  await expect((await openFootMenu(page)).getByLabel('Workspace', { exact: true })).toHaveValue('user:own');
});

test('a refused choice of workspace says why', async ({ page, openAs }) => {
  await openAs('choice-refused');
  await (await openFootMenu(page)).getByLabel('Workspace', { exact: true }).selectOption('Mara Lind’s workspace');
  await expect(page.locator('.workspace-switch').getByRole('alert')).toHaveText('You are not in that workspace any more.');
  await expect(page).toHaveURL('/');
});

test('settings show the sections a person may see, the first one at the start', async ({ page, openAs }) => {
  await openAs('key', '/settings');
  const list = page.getByRole('navigation', { name: 'Settings' });
  await expect(list.getByRole('link')).toContainText(['Modules and plugins', 'Workspace']);
  await expect(list.getByRole('link', { name: 'Words' })).toHaveCount(0);
  await expect(list.locator('[aria-current="page"]')).toHaveText('Modules and plugins');
  await list.getByRole('link', { name: 'Workspace' }).click();
  await expect(page).toHaveURL('/settings/workspace');
  await openAs('invited', '/settings');
  await expect(page.getByRole('navigation', { name: 'Settings' })).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Modules' })).toBeVisible();
});

test('a public page needs no session, and a page for print asks for one', async ({ page, openAs }) => {
  await openAs('nobody', '/fixture/public');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('A page on its own');
  await expect(page).toHaveTitle('A public page · Ever Pinler');
  await page.goto('/fixture/print/report-1');
  await expectSignInScreen(page);
  await page.getByLabel('Workspace access key').fill('pk_made_up_key_of_forty_characters_00000');
  await page.getByRole('button', { name: 'Connect' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('A page on its own');
});

test('a server that does not answer leaves a way to ask again', async ({ page, openAs }) => {
  let isDown = true;
  await page.route('**/api/boot', (route) => (isDown ? route.abort() : route.continue()));
  await openAs('key');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Workspace unavailable');
  isDown = false;
  await page.getByRole('button', { name: 'Reload view' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
});
