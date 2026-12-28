import { spawn, type ChildProcess } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createServer, type Server } from 'node:http';
import { once } from 'node:events';
import { resolve } from 'node:path';
import { expect, test } from '@playwright/test';
import type { LoginMethods } from '../../src/components/login-account';

const allMethods: LoginMethods = {
  everId: true,
  emailPassword: true,
  magicLink: true,
  social: ['google', 'github', 'facebook', 'linkedin']
};
let methods = allMethods;
let startOffered = false;
let methodsServer: Server;
let next: ChildProcess;
let appOrigin: string;
let fixtureOrigin: string;

async function listen(server: Server) {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing loopback test address');
  return address.port;
}
test.beforeAll(async () => {
  methodsServer = createServer((req, res) => {
    if (req.url === '/v1/auth/methods') {
      res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' });
      return res.end(JSON.stringify(methods));
    }
    if (req.url === '/api/auth/anonymous') {
      res.writeHead(startOffered ? 200 : 404, { 'content-type': 'application/json', 'cache-control': 'no-store' });
      return res.end(JSON.stringify(startOffered ? { challenge: 'fixture', bits: 1 } : { message: 'unavailable' }));
    }
    if (req.url === '/authorize') {
      res.writeHead(200, { 'content-type': 'text/html' });
      return res.end('<main><h1>Test sign-in provider</h1></main>');
    }
    res.writeHead(401, { 'content-type': 'application/json' });
    res.end('{}');
  });
  fixtureOrigin = 'http://127.0.0.1:' + (await listen(methodsServer));
  const reservation = createServer();
  const port = await listen(reservation);
  await new Promise<void>((resolveClose) => reservation.close(() => resolveClose()));
  appOrigin = 'http://127.0.0.1:' + port;
  const webDir = resolve(__dirname, '../..');
  next = spawn(
    process.execPath,
    [resolve(webDir, 'node_modules/next/dist/bin/next'), 'start', '-H', '127.0.0.1', '-p', String(port)],
    {
      cwd: webDir,
      windowsHide: true,
      stdio: 'ignore',
      env: {
        ...process.env,
        PINLER_PUBLIC_URL: appOrigin,
        PINLER_API_URL: fixtureOrigin + '/v1',
        PINLER_TERMS_URL: 'https://example.com/terms',
        PINLER_PRIVACY_URL: 'https://example.com/privacy',
        PINLER_WEB_SESSION_SECRET: randomBytes(32).toString('base64url')
      }
    }
  );
  await expect
    .poll(
      async () => {
        if (next.exitCode !== null) throw new Error('The local web fixture exited.');
        return fetch(appOrigin)
          .then((r) => r.status)
          .catch(() => 0);
      },
      { timeout: 30_000 }
    )
    .toBe(200);
});
test.afterAll(async () => {
  next?.kill();
  if (methodsServer) {
    methodsServer.closeAllConnections();
    await new Promise<void>((resolveClose) => methodsServer.close(() => resolveClose()));
  }
});
test.beforeEach(() => {
  methods = allMethods;
  startOffered = false;
});

test('presents configured methods in family order and preserves a research deep link', async ({
  page
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1440, height: 960 });
  const path = '/projects/example/runs/abc?from=history#run-observation-2';
  const calls: Array<Record<string, unknown>> = [];
  await page.route('**/api/auth/sign-in/social', async (route) => {
    calls.push(route.request().postDataJSON());
    await route.fulfill({ json: { url: fixtureOrigin + '/authorize' } });
  });
  await page.goto(appOrigin + path);
  await expect(page.getByRole('heading', { name: 'Sign in to your workspace' })).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Sign in with Ever ID' })).toBeFocused();
  for (const name of ['Google', 'GitHub', 'Facebook', 'LinkedIn']) {
    await expect(page.getByRole('button', { name: 'Sign in with ' + name })).toBeVisible();
  }
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Test sign-in provider' })).toBeVisible();
  expect(calls).toEqual([
    {
      provider: 'ever-id',
      callbackURL: path,
      errorCallbackURL: '/projects/example/runs/abc?from=history&error=sign_in_failed#run-observation-2',
      disableRedirect: true
    }
  ]);
});

test('offers a start without an account at the front door only, when the installation allows it', async ({ page }) => {
  await page.goto(appOrigin);
  await expect(page.getByRole('heading', { name: 'Sign in to your workspace' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Start without an account' })).toHaveCount(0);
  startOffered = true;
  await page.goto(appOrigin);
  const start = page.getByRole('link', { name: 'Start without an account' });
  await expect(start).toHaveAttribute('href', '/start');
  await expect(page.getByText('Sign up later to keep your work.')).toBeVisible();
  await page.goto(appOrigin + '/projects/example/runs');
  await expect(page.getByRole('heading', { name: 'Sign in to your workspace' })).toBeVisible();
  await expect(start).toHaveCount(0);
  await page.goto(appOrigin);
  await page.getByRole('button', { name: 'Use a workspace access key' }).click();
  await expect(start).toHaveCount(0);
});

test('keeps the key form and email alternatives usable in a narrow dark viewport', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ colorScheme: 'dark' });
  const calls: Array<{ path: string; body: Record<string, string> }> = [];
  await page.route('**/api/auth/**', async (route) => {
    const path = new URL(route.request().url()).pathname;
    calls.push({ path, body: route.request().postDataJSON() });
    if (path.endsWith('/sign-in/email'))
      return route.fulfill({
        status: 401,
        json: { code: 'INVALID_EMAIL_OR_PASSWORD', message: 'Invalid email or password.' }
      });
    await route.fulfill({ json: { status: true } });
  });
  await page.goto(appOrigin);
  await page.getByLabel('Email address').fill('reader@example.test');
  await page.getByLabel('Password', { exact: true }).fill('temporary-password');
  await page.getByRole('button', { name: 'Sign in', exact: true }).click();
  await expect(page.locator('main').getByRole('alert')).toHaveText('Invalid email or password.');
  await page.getByRole('button', { name: 'Forgot password?' }).click();
  await expect(page.getByLabel('Email address')).toHaveValue('reader@example.test');
  await page.getByRole('button', { name: 'Send reset link' }).click();
  await expect(page.locator('main').getByRole('status')).toContainText(
    'If an account uses this address'
  );
  expect(calls.at(-1)?.body.redirectTo).toBe('/reset-password');
  await page.getByRole('button', { name: 'Back to sign in' }).click();
  await page.getByRole('button', { name: 'Create an account' }).click();
  await page.getByLabel('Name', { exact: true }).fill('Researcher');
  await page.getByLabel('Password', { exact: true }).fill('temporary-password');
  await page.getByRole('button', { name: 'Create account', exact: true }).click();
  await expect(page.locator('main').getByRole('status')).toContainText('verify');
  expect(calls.at(-1)?.body.name).toBe('Researcher');
  await page.getByRole('button', { name: 'Back to sign in' }).click();
  await page.getByRole('button', { name: 'Email me a sign-in link' }).click();
  await page.getByRole('button', { name: 'Send sign-in link' }).click();
  await expect(page.locator('main').getByRole('status')).toContainText('sign-in link');
  await page.getByRole('button', { name: 'Back to sign in' }).click();
  await page.getByRole('button', { name: 'Use a workspace access key' }).click();
  await expect(page.getByLabel('Workspace access key')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Connect', exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  expect(calls.map((call) => call.path)).toEqual([
    '/api/auth/sign-in/email',
    '/api/auth/request-password-reset',
    '/api/auth/sign-up/email',
    '/api/auth/sign-in/magic-link'
  ]);
});

test('hides unavailable methods, rejects malformed reset links and verifies matching passwords', async ({
  page
}) => {
  methods = { everId: false, emailPassword: false, magicLink: false, social: [] };
  await page.goto(appOrigin);
  await expect(page.getByLabel('Workspace access key')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Sign in with Ever ID' })).toHaveCount(0);
  await page.goto(appOrigin + '/reset-password');
  await expect(page.locator('main').getByRole('alert')).toContainText('incomplete or expired');
  await page.goto(appOrigin + '/reset-password?token=fixture-reset-token');
  const payloads: unknown[] = [];
  await page.route('**/api/auth/reset-password', async (route) => {
    payloads.push(route.request().postDataJSON());
    await route.fulfill({ json: { status: true } });
  });
  await page.getByLabel('New password', { exact: true }).fill('replacement-password');
  await page.getByLabel('Confirm new password').fill('a-different-password');
  await page.getByRole('button', { name: 'Update password' }).click();
  await expect(page.locator('main').getByRole('alert')).toContainText('must match');
  expect(payloads).toHaveLength(0);
  await page.getByLabel('Confirm new password').fill('replacement-password');
  await page.getByRole('button', { name: 'Update password' }).click();
  await expect(page.getByRole('heading', { name: 'Password updated' })).toBeVisible();
  expect(payloads).toEqual([{ token: 'fixture-reset-token', newPassword: 'replacement-password' }]);
  expect(new URL(page.url()).search).toBe('');
});

test('opens Ever ID registration and the doors linked from the website', async ({ page }) => {
  methods = { everId: true, emailPassword: false, magicLink: false, social: [] };
  const calls: Array<Record<string, unknown>> = [];
  await page.route('**/api/auth/sign-in/social', async (route) => {
    calls.push(route.request().postDataJSON());
    await route.fulfill({ json: { url: fixtureOrigin + '/authorize' } });
  });
  await page.goto(appOrigin + '/');
  await page.getByRole('button', { name: 'Create your Ever ID' }).click();
  await expect(page.getByRole('heading', { name: 'Test sign-in provider' })).toBeVisible();
  await page.goto(appOrigin + '/account/sign-in?provider=ever-id');
  await expect(page.getByRole('heading', { name: 'Test sign-in provider' })).toBeVisible();
  await page.goto(appOrigin + '/account/sign-in?mode=signup');
  await expect(page.getByRole('heading', { name: 'Test sign-in provider' })).toBeVisible();
  const registration = { prompt: 'create' };
  const failure = '/?error=sign_in_failed';
  expect(calls).toEqual([
    { provider: 'ever-id', callbackURL: '/', errorCallbackURL: failure, disableRedirect: true,
      additionalParams: registration },
    { provider: 'ever-id', callbackURL: '/', errorCallbackURL: failure, disableRedirect: true },
    { provider: 'ever-id', callbackURL: '/', errorCallbackURL: failure, disableRedirect: true,
      additionalParams: registration }
  ]);
  methods = allMethods;
  await page.goto(appOrigin + '/account/sign-in?mode=signup');
  await expect(page.getByRole('heading', { name: 'Create an account' })).toBeVisible();
  expect(calls).toHaveLength(3);
});

test('keeps a typed key or password out of the address when a form is sent before the page script runs', async ({
  browser
}) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  const key = 'k'.repeat(40);
  methods = { everId: false, emailPassword: false, magicLink: false, social: [] };
  await page.goto(appOrigin);
  await page.getByLabel('Workspace access key').fill(key);
  await page.getByRole('button', { name: 'Connect' }).click();
  await expect(page.getByLabel('Workspace access key')).toBeVisible();
  expect(new URL(page.url()).search).toBe('');
  methods = allMethods;
  await page.goto(appOrigin);
  await page.getByLabel('Email address').fill('lea@example.com');
  await page.getByLabel('Password', { exact: true }).fill('fixture-password');
  await page.getByRole('button', { name: 'Sign in', exact: true }).click();
  await expect(page.getByLabel('Email address')).toBeVisible();
  expect(new URL(page.url()).search).toBe('');
  await page.goto(appOrigin + '/reset-password?token=fixture-reset-token');
  await page.getByLabel('New password', { exact: true }).fill('replacement-password');
  await page.getByLabel('Confirm new password').fill('replacement-password');
  await page.getByRole('button', { name: 'Update password' }).click();
  await expect(page.getByLabel('New password', { exact: true })).toBeVisible();
  expect(new URL(page.url()).search).toBe('?token=fixture-reset-token');
  await context.close();
});

for (const [door, path, opening] of [
  ['sign-in', '/', 'By continuing you'],
  ['start without an account', '/start', 'By using this workspace you']
])
  test(`names the installation's Terms where a person opens a workspace: ${door}`, async ({ page }) => {
    await page.goto(appOrigin + path);
    const notice = page.getByText(opening);
    await expect(notice).toHaveText(`${opening} agree to the Terms and acknowledge the Privacy Policy.`);
    const terms = notice.getByRole('link', { name: 'Terms' });
    await expect(terms).toHaveAttribute('href', 'https://example.com/terms');
    await expect(terms).toHaveAttribute('target', '_blank');
    const privacy = notice.getByRole('link', { name: 'Privacy Policy' });
    await expect(privacy).toHaveAttribute('href', 'https://example.com/privacy');
  });
