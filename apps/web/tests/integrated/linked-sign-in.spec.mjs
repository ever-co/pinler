import { randomBytes } from 'node:crypto';
import { setTimeout as delay } from 'node:timers/promises';
import { expect, test } from '@playwright/test';
import { startAccountHost } from '../fixtures/account-host.mjs';

test('connects a verified provider to the same research workspace and removes it on request', async ({
  page,
  browser
}) => {
  test.setTimeout(100_000);
  const { origin, issuer, mailbox, operator, close } = await startAccountHost({
    magicLink: false,
    social: ['google', 'github', 'facebook', 'linkedin']
  });
  const email = 'linking@example.test';
  const password = randomBytes(22).toString('base64url');
  let subject = 'first-identity',
    address = 'original@example.test',
    allow = true;
  async function openSettings() {
    await page.getByRole('link', { name: 'Sign-in methods', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Connected methods' })).toBeVisible();
  }
  async function signOut() {
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Sign in to your workspace' })).toBeVisible();
  }
  async function signInWithEmail() {
    await page.getByLabel('Email address').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Sign in', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
  }
  async function accounts() {
    const result = await page.request.get(origin + '/api/auth/list-accounts');
    expect(result.status()).toBe(200);
    const rows = await result.json();
    for (const row of rows)
      expect(Object.keys(row).sort()).toEqual(['canDisconnect', 'id', 'providerId']);
    return rows;
  }
  try {
    await page.route(issuer.origin + '/authorize*', async (route) => {
      const request = new URL(route.request().url());
      const denied = new URL('/api/auth/callback/ever-id', origin);
      denied.searchParams.set('state', request.searchParams.get('state'));
      denied.searchParams.set('error', 'access_denied');
      const location = allow
        ? origin + issuer.authorize(request.href, origin, subject, address)
        : denied.href;
      await route.fulfill({ status: 302, headers: { location } });
    });
    await page.goto(origin);
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await openSettings();
    await expect(page.getByText('Keep this method until you connect another.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Disconnect Ever ID' })).toHaveCount(0);
    expect((await accounts()).map((row) => [row.providerId, row.canDisconnect])).toEqual([
      ['ever-id', false]
    ]);
    await signOut();

    await page.getByRole('button', { name: 'Create an account' }).click();
    await page.getByLabel('Name', { exact: true }).fill('Researcher');
    await page.getByLabel('Email address').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Create account', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Check your inbox' })).toBeVisible();
    await page.goto(origin + mailbox.latestPath('/verify-email'));
    await page.getByLabel('Project name').fill('Linked research');
    await page.getByLabel('Site domain').fill('example.test');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page.getByRole('link', { name: 'Linked research', exact: true })).toBeVisible();
    const projects = await (await page.request.get(origin + '/api/research/projects')).json();
    expect(projects.length).toBe(1);
    await signOut();
    subject = 'linked-identity';
    address = email;
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await expect(page.locator('main').getByRole('alert')).toContainText('open Sign-in methods');
    expect((await page.request.get(origin + '/api/research/projects')).status()).toBe(401);
    await signInWithEmail();
    await openSettings();
    await expect(page.getByText('Email and password', { exact: true })).toBeVisible();
    for (const provider of ['Google', 'GitHub', 'Facebook', 'LinkedIn']) {
      await expect(page.getByRole('button', { name: 'Connect ' + provider })).toBeEnabled();
    }
    const connect = page.getByRole('button', { name: 'Connect Ever ID', exact: true });
    await test.step('renders the fresh-session instruction returned by the account service', async () => {
      await page.route(
        '**/api/auth/link-social',
        (route) => route.fulfill({ status: 403, json: { code: 'SESSION_NOT_FRESH' } }),
        { times: 1 }
      );
      await connect.click();
      await expect(page.getByRole('button', { name: 'Sign out to continue' })).toBeVisible();
      await expect(connect).toBeDisabled();
      await page.reload();
      await expect(connect).toBeEnabled();
    });
    await connect.focus();
    allow = false;
    await page.keyboard.press('Enter');
    await expect(
      page.getByRole('alert').filter({ hasText: 'The provider did not connect' })
    ).toBeVisible();
    expect((await accounts()).map((row) => row.providerId)).toEqual(['credential']);
    allow = true;
    await connect.click();
    await expect(page).toHaveURL(origin + '/account/sign-in');
    const remove = page.getByRole('button', { name: 'Disconnect Ever ID' });
    await expect(remove).toBeVisible();
    expect((await accounts()).map((row) => row.providerId).sort()).toEqual(['credential', 'ever-id']);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.emulateMedia({ colorScheme: 'dark' });
    await expect(remove).toBeInViewport();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
    await page.screenshot({ path: test.info().outputPath('linked-methods-phone.png'), fullPage: true });
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.emulateMedia({ colorScheme: 'light' });
    await page.screenshot({
      path: test.info().outputPath('linked-methods-desktop.png'),
      fullPage: true
    });
    await signOut();
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await expect(page.getByRole('link', { name: 'Linked research', exact: true })).toBeVisible();
    expect(
      (await (await page.request.get(origin + '/api/research/projects')).json()).map((row) => row.id)
    ).toEqual([projects[0].id]);
    await openSettings();
    await remove.click();
    await expect(page.getByRole('status').filter({ hasText: 'Ever ID disconnected.' })).toBeVisible();
    await expect(connect).toBeVisible();
    await expect(page.getByRole('button', { name: 'Disconnect Email and password' })).toHaveCount(0);
    expect((await accounts()).map((row) => row.providerId)).toEqual(['credential']);
    await signOut();
    const attempt = page.waitForResponse(
      (r) => r.url() === origin + '/api/auth/sign-in/social' && r.request().method() === 'POST'
    );
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    const response = await attempt;
    if (response.status() === 429) {
      const seconds = Number((await response.headerValue('retry-after')) || 10);
      expect(seconds).toBeGreaterThanOrEqual(0);
      expect(seconds).toBeLessThanOrEqual(60);
      await delay((seconds + 1) * 1000);
      await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    }
    await expect(page.locator('main').getByRole('alert')).toContainText('open Sign-in methods');
    await signInWithEmail();
    await expect(page.getByRole('link', { name: 'Linked research', exact: true })).toBeVisible();

    const keyBrowser = await browser.newContext();
    try {
      const keyPage = await keyBrowser.newPage();
      await keyPage.goto(origin + '/account/sign-in');
      await keyPage.getByRole('button', { name: 'Use a workspace access key' }).click();
      await keyPage.getByLabel('Workspace access key').fill(operator);
      await keyPage.getByRole('button', { name: 'Connect', exact: true }).click();
      await expect(keyPage).toHaveURL(origin + '/');
      await expect(keyPage.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
      await expect(keyPage.getByRole('link', { name: 'Sign-in methods' })).toHaveCount(0);
      expect((await keyPage.request.get(origin + '/api/auth/list-accounts')).status()).toBe(401);
    } finally {
      await keyBrowser.close();
    }
  } finally {
    await close();
  }
});
