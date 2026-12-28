import { randomBytes } from 'node:crypto';
import { expect, test } from '@playwright/test';
import { startAccountHost } from '../fixtures/account-host.mjs';

test('signs in through Ever ID, verified email and mail links and preserves separate workspaces', async ({
  page,
  browser
}) => {
  test.setTimeout(95_000);
  const { origin, issuer, mailbox, operator, close } = await startAccountHost();
  async function signOut() {
    const session = (await page.context().cookies(origin)).find((cookie) =>
      cookie.name.endsWith('pinler-id.session_token')
    );
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    try {
      await expect(page.getByRole('heading', { name: 'Sign in to your workspace' })).toBeVisible();
    } catch (error) {
      if (issuer.logouts.at(-1)?.accepted === false)
        throw new Error('Issuer refused logout: ' + JSON.stringify(issuer.logouts.at(-1)));
      throw error;
    }
    const sessionCookie = /^(?:(?:__Secure-)?pinler-id\.|pinler_session$|pinler_workspace$)/;
    const browserCookies = await page.context().cookies(origin);
    const leftover = browserCookies.map((cookie) => cookie.name).filter((name) => sessionCookie.test(name));
    expect(leftover).toEqual([]);
    if (session) {
      const stale = await page.request.get(origin + '/api/research/projects', {
        headers: { cookie: session.name + '=' + session.value }
      });
      expect(stale.status()).toBe(401);
    }
    return session;
  }
  async function signInEmail(email, password) {
    await page.getByLabel('Email address').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Sign in', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
  }
  async function useMail(path) {
    const link = mailbox.latestPath(path);
    await page.goto(origin + link);
    return link;
  }
  async function projects() {
    const response = await page.request.get(origin + '/api/research/projects');
    expect(response.status()).toBe(200);
    return response.json();
  }
  try {
    let consent = false;
    await page.route(issuer.origin + '/authorize*', async (route) => {
      if (!consent) {
        const request = new URL(route.request().url());
        const callback = new URL('/api/auth/callback/ever-id', origin);
        callback.searchParams.set('error', 'access_denied');
        callback.searchParams.set('state', request.searchParams.get('state'));
        return route.fulfill({ status: 302, headers: { location: callback.href } });
      }
      const callback = issuer.authorize(
        route.request().url(),
        origin,
        'browser-linked',
        'member@example.test'
      );
      await route.fulfill({ status: 302, headers: { location: origin + callback } });
    });
    await page.goto(origin + '/?authError=1');
    await expect(page.locator('main').getByRole('alert')).toContainText(
      'Sign-in could not be completed'
    );
    await page.goto(origin + '/providers');
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await expect(page.locator('main').getByRole('alert')).toContainText(
      'Sign-in could not be completed'
    );
    expect((await page.request.get(origin + '/api/research/projects')).status()).toBe(401);
    consent = true;
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await expect(page).toHaveURL(origin + '/providers');
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
    await page.goto(origin + '/projects/new');
    await page.getByLabel('Project name').fill('Member research');
    await page.getByLabel('Site domain').fill('example.test');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect.poll(async () => (await projects()).map((r) => r.name)).toEqual(['Member research']);
    const stale = await signOut();
    expect(issuer.logouts).toHaveLength(1);
    expect(issuer.logouts[0].accepted).toBe(true);
    await test.info().attach('controlled-issuer-logout', {
      body: JSON.stringify(issuer.logouts[0]),
      contentType: 'application/json'
    });
    for (const params of [
      { client_id: 'pinler', post_logout_redirect_uri: origin + '/unregistered' },
      { client_id: 'pinler', post_logout_redirect_uri: origin + '/', id_token_hint: 'unissued' }
    ]) {
      const rejected = await page.request.get(issuer.origin + '/logout', { params, maxRedirects: 0 });
      expect(rejected.status()).toBe(400);
    }
    expect(stale).toBeDefined();
    const normalCookie = 'pinler-id.session_token';
    const secureCookie = '__Secure-' + normalCookie;
    const accountCookies = async () => (await page.context().cookies()).map((cookie) => cookie.name);
    await page.context().addCookies([
      { ...stale, name: normalCookie, secure: false },
      { ...stale, name: secureCookie, secure: true }
    ]);
    expect(await accountCookies()).toEqual(expect.arrayContaining([normalCookie, secureCookie]));
    await page.goto(origin);
    await page.getByRole('button', { name: 'Use a workspace access key' }).click();
    await page.getByLabel('Workspace access key').fill(operator);
    const connection = page.waitForResponse(
      (r) => r.url() === origin + '/api/session' && r.request().method() === 'POST'
    );
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    const headers = await (await connection).headerValues('set-cookie');
    for (const name of [normalCookie, secureCookie]) {
      const expiration = headers.find((entry) => entry.startsWith(name + '=;'));
      expect(Boolean(expiration)).toBe(true);
      for (const attr of ['Path=/', 'HttpOnly', 'SameSite=Lax', 'Max-Age=0']) {
        expect(expiration.toLowerCase().includes(attr.toLowerCase())).toBe(true);
      }
      if (name === secureCookie) expect(/;\s*Secure(?:;|$)/i.test(expiration)).toBe(true);
    }
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
    expect(await accountCookies()).not.toContain(normalCookie);
    expect(await accountCookies()).not.toContain(secureCookie);
    expect(await projects()).toEqual([]);
    await signOut();

    const address = 'analyst@example.test',
      password = randomBytes(22).toString('base64url');
    await page.getByRole('button', { name: 'Create an account' }).click();
    await page.getByLabel('Name', { exact: true }).fill('Analyst');
    await page.getByLabel('Email address').fill(address);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Create account', exact: true }).click();
    await expect(page.locator('main').getByRole('status')).toContainText('verify');
    await useMail('/verify-email');
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
    expect(await projects()).toEqual([]);
    await signOut();
    await signInEmail(address, password);
    await signOut();

    await page.getByRole('button', { name: 'Forgot password?' }).click();
    await page.getByLabel('Email address').fill(address);
    await page.getByRole('button', { name: 'Send reset link' }).click();
    await expect(page.locator('main').getByRole('status')).toContainText('reset link');
    await useMail('/reset-password/');
    const replacement = randomBytes(22).toString('base64url');
    await page.getByLabel('New password', { exact: true }).fill(replacement);
    await page.getByLabel('Confirm new password').fill(replacement);
    await page.getByRole('button', { name: 'Update password' }).click();
    await expect(page.getByRole('heading', { name: 'Password updated' })).toBeVisible();
    await page.getByRole('link', { name: 'Back to sign in' }).click();
    await signInEmail(address, replacement);
    await signOut();

    await page.getByRole('button', { name: 'Email me a sign-in link' }).click();
    await page.getByLabel('Email address').fill(address);
    await page.getByRole('button', { name: 'Send sign-in link' }).click();
    await expect(page.locator('main').getByRole('status')).toContainText('sign-in link');
    const oneTime = await useMail('/magic-link/verify');
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
    await signOut();
    const isolated = await browser.newContext();
    try {
      const stranger = await isolated.newPage();
      await stranger.goto(origin + oneTime);
      await stranger.goto(origin);
      await expect(stranger.getByRole('button', { name: 'Sign in with Ever ID' })).toBeVisible();
      expect((await stranger.request.get(origin + '/api/research/projects')).status()).toBe(401);
    } finally {
      await isolated.close();
    }
  } finally {
    await close();
  }
});
