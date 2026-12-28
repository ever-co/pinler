// SPDX-License-Identifier: Apache-2.0
import type { Request } from '@playwright/test';
import { startAccountHost, type SignInMethods } from '../frame/hosts.ts';
import { expect, test } from '../frame/index.ts';

const allMethods: SignInMethods = {
  everId: true,
  emailPassword: true,
  magicLink: true,
  social: ['google', 'github', 'facebook', 'linkedin']
};
const keyAlone: SignInMethods = { everId: false, emailPassword: false, magicLink: false, social: [] };
let host: Awaited<ReturnType<typeof startAccountHost>>;
let appOrigin: string;
let fixtureOrigin: string;

test.beforeEach(async () => {
  host = await startAccountHost(allMethods);
  await host.restart({
    PINLER_TERMS_URL: 'https://example.com/terms',
    PINLER_PRIVACY_URL: 'https://example.com/privacy'
  });
  appOrigin = host.origin;
  fixtureOrigin = host.standIn.origin;
  const provider = {
    name: 'the page of the sign-in provider',
    request: { url: fixtureOrigin + '/authorize' },
    answer: { text: '<main><h1>Test sign-in provider</h1></main>' }
  };
  host.standIn.book.add({ exchanges: [provider] }, '.');
});
test.afterEach(() => host.close());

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

test('keeps the key form and email alternatives usable in a narrow dark viewport', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ colorScheme: 'dark' });
  const calls: Array<{ path: string; body: Record<string, string> }> = [];
  await page.route('**/api/auth/**', async (route) => {
    // The card asks whether a person may start without an account. That sends nothing of theirs.
    if (route.request().method() === 'GET') return route.continue();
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
  await host.offer(keyAlone);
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
  await host.offer({ ...keyAlone, everId: true });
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
  await host.offer(allMethods);
  await page.goto(appOrigin + '/account/sign-in?mode=signup');
  await expect(page.getByRole('heading', { name: 'Create an account' })).toBeVisible();
  expect(calls).toHaveLength(3);
});

test('keeps a typed key or password out of the address when the browser sends the form by itself', async ({ page }) => {
  /** Sends the form around a field without the script of the page, and gives the parameters of the address it goes to. */
  async function sentAlone(label: string) {
    const isForm = (request: Request) => request.isNavigationRequest() && request.method() === 'POST';
    const sent = page.waitForRequest(isForm);
    const arrived = page.waitForEvent('load');
    await page.getByLabel(label, { exact: true }).evaluate((input: HTMLInputElement) => input.form?.submit());
    const { search } = new URL((await sent).url());
    await arrived;
    return search;
  }
  await host.offer(keyAlone);
  await page.goto(appOrigin);
  await page.getByLabel('Workspace access key').fill('k'.repeat(40));
  expect(await sentAlone('Workspace access key')).toBe('');
  await host.offer(allMethods);
  await page.goto(appOrigin);
  await page.getByLabel('Email address').fill('lea@example.com');
  await page.getByLabel('Password', { exact: true }).fill('fixture-password');
  expect(await sentAlone('Password')).toBe('');
  await page.goto(appOrigin + '/reset-password?token=fixture-reset-token');
  await page.getByLabel('New password', { exact: true }).fill('replacement-password');
  await page.getByLabel('Confirm new password').fill('replacement-password');
  expect(await sentAlone('New password')).toBe('?token=fixture-reset-token');
});

for (const [door, path, opening] of [
  ['sign-in', '/', 'By continuing you'],
  ['start without an account', '/start', 'By using this workspace you']
] as const)
  test(`names the installation's Terms where a person opens a workspace: ${door}`, async ({ page }) => {
    // The start goes on to the workspace at once. Without an answer to it, the page stays for a look.
    await page.route('**/api/auth/anonymous', () => undefined);
    await page.goto(appOrigin + path);
    const notice = page.getByText(opening);
    await expect(notice).toHaveText(`${opening} agree to the Terms and acknowledge the Privacy Policy.`);
    const terms = notice.getByRole('link', { name: 'Terms' });
    await expect(terms).toHaveAttribute('href', 'https://example.com/terms');
    await expect(terms).toHaveAttribute('target', '_blank');
    const privacy = notice.getByRole('link', { name: 'Privacy Policy' });
    await expect(privacy).toHaveAttribute('href', 'https://example.com/privacy');
  });
