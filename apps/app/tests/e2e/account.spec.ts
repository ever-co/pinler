// SPDX-License-Identifier: Apache-2.0
// The account pages "Sign-in methods" and "Integration keys", against the stand-in's account calls.
import type { Locator, Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { expectSignInScreen } from './stand-ins.ts';

const heading = (page: Page) => page.getByRole('heading', { level: 1 });
const connected = (page: Page) => page.getByRole('list', { name: 'Connected methods' });
const offered = (page: Page) => page.getByRole('list', { name: 'Connect a provider' });
const issued = (page: Page) => page.getByRole('list', { name: 'Issued keys' });
const status = (page: Page) => page.getByRole('main').getByRole('status');
const alert = (page: Page) => page.getByRole('main').getByRole('alert');
/** The name of a row of a settings list, and the line under it. */
const words = (row: Locator) => row.locator(':scope > span > span > span');

/** The clipboard of the page takes the text, or refuses it as a browser without the permission does. */
async function clipboard(page: Page, takes: boolean) {
  await page.addInitScript((accepts) => {
    const writeText = (copied: string) => {
      Object.assign(window, { copied });
      return accepts ? Promise.resolve() : Promise.reject(new DOMException('Not allowed', 'NotAllowedError'));
    };
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  }, takes);
}

test('each method says what it allows, and one is disconnected', async ({ page, openAs }) => {
  await openAs('sign-in-methods', '/account/sign-in');
  await expect(heading(page)).toHaveText('Sign-in methods');
  const rows = connected(page).getByRole('listitem');
  await expect(rows).toHaveCount(5);
  await expect(words(rows.nth(0))).toHaveText(['Email and password', 'Connected']);
  await expect(words(rows.nth(1))).toHaveText(['Ever ID', 'Keep this method until you connect another.']);
  await expect(words(rows.nth(2))).toHaveText(['GitHub', 'Connected']);
  await expect(words(rows.nth(3))).toHaveText(['Facebook', 'Disabled in this workspace']);
  await expect(words(rows.nth(4))).toHaveText(['Email sign-in link', 'Available for your verified email address']);
  await expect(rows.nth(2).getByRole('button')).toHaveText('Disconnect GitHub');
  await expect(rows.nth(3).getByRole('button')).toHaveText('Disconnect Facebook');
  await expect(rows.getByRole('button')).toHaveCount(2);
  await expect(page.getByText('Use the verified email address for this account to keep your projects together.')).toBeVisible();
  const providers = offered(page).getByRole('listitem');
  await expect(words(providers)).toHaveText(['Google', 'LinkedIn']);
  await expect(providers.getByRole('button')).toHaveText(['Connect', 'Connect']);
  await expect(offered(page).getByRole('button', { name: 'Connect LinkedIn' })).toBeVisible();
  await page.getByRole('button', { name: 'Disconnect GitHub' }).click();
  await expect(status(page)).toHaveText('GitHub disconnected.');
  await expect(connected(page).getByText('GitHub', { exact: true })).toHaveCount(0);
  await expect(offered(page).getByRole('button', { name: 'Connect GitHub' })).toBeVisible();
});

test('a provider that did not connect sends the person back with what to do', async ({ page, openAs }) => {
  await openAs('sign-in-methods', '/account/sign-in');
  await page.getByRole('button', { name: 'Connect Google' }).click();
  await expect(page).toHaveURL('/account/sign-in?error=link');
  await expect(alert(page)).toHaveText(
    'The provider did not connect. Sign in to the provider with the verified email used for this workspace and try again.',
  );
  // The next change takes the sentence away.
  await page.getByRole('button', { name: 'Disconnect Facebook' }).click();
  await expect(status(page)).toHaveText('Facebook disconnected.');
  await expect(alert(page)).toHaveCount(0);
});

test('the last way in stays', async ({ page, openAs }) => {
  await openAs('last-method', '/account/sign-in');
  await page.getByRole('button', { name: 'Disconnect GitHub' }).click();
  await expect(alert(page)).toHaveText('Keep at least one available sign-in method. Connect another provider first.');
  await expect(connected(page).getByText('GitHub', { exact: true })).toBeVisible();
});

test('an old session changes nothing until the person signs in again', async ({ page, openAs }) => {
  await openAs('old-session', '/account/sign-in');
  await page.getByRole('button', { name: 'Disconnect GitHub' }).click();
  await expect(alert(page)).toContainText('Sign in again before changing these methods.');
  await expect(alert(page).getByRole('button')).toHaveText('Sign out to continue');
  await expect(page.getByRole('button', { name: 'Connect Google' })).toBeDisabled();
  await page.goto('/account/integration-keys');
  await page.getByLabel('Key name').fill('Reporting');
  await page.getByRole('button', { name: 'Create key' }).click();
  await expect(alert(page)).toContainText('Sign in again before changing keys.');
  await expect(alert(page).getByRole('button')).toHaveText('Sign out to continue');
  await expect(page.getByRole('button', { name: 'Create key' })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Revoke Agency dashboard' })).toBeDisabled();
  await page.getByRole('button', { name: 'Sign out to continue' }).click();
  await expectSignInScreen(page);
});

test('an ended session says how to come back', async ({ page, openAs }) => {
  await openAs('ended-session', '/account/sign-in');
  await expect(alert(page)).toContainText('Your session expired.');
  await expect(alert(page)).toContainText('to manage your methods.');
  await expect(page.getByRole('link', { name: 'Sign in again' })).toHaveAttribute('href', '/account/sign-in');
  await expect(page.getByRole('button', { name: 'Try again' })).toHaveCount(0);
  await page.goto('/account/integration-keys');
  await expect(alert(page)).toContainText('Your session expired.');
  await expect(alert(page)).toContainText('to manage your keys.');
  await expect(page.getByRole('link', { name: 'Sign in again' })).toHaveAttribute('href', '/account/integration-keys');
  await expect(page.getByRole('button', { name: 'Create key' })).toBeDisabled();
});

test('a list that could not be read is read again', async ({ page, openAs }) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route('**/api/auth/list-accounts', async (route) => {
    await held;
    await route.continue();
  });
  await openAs('failing-read', '/account/sign-in');
  await expect(page.getByRole('status').filter({ hasText: 'Loading sign-in methods…' })).toBeVisible();
  release();
  await expect(alert(page)).toHaveText('Could not load or update your sign-in methods. Try again.');
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(connected(page).getByRole('listitem')).toHaveCount(5);
  await expect(alert(page)).toHaveCount(0);
});

test('an answer that is no list of methods is told as a failure', async ({ page, openAs }) => {
  await page.route('**/api/auth/list-accounts', (route) => route.fulfill({ json: { methods: [] } }));
  await openAs('sign-in-methods', '/account/sign-in');
  await expect(alert(page)).toHaveText('Could not load or update your sign-in methods. Try again.');
  await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
});

test('a person without a method the server reports reads so', async ({ page, openAs }) => {
  await page.route('**/api/auth/list-accounts', (route) => route.fulfill({ json: [] }));
  await openAs('account', '/account/sign-in');
  await expect(page.getByText('No connected methods reported.')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Connect a provider' })).toHaveCount(0);
});

test('the issued keys show their access and dates, and one that expired cannot be revoked', async ({ page, openAs }) => {
  await openAs('sign-in-methods', '/account/integration-keys');
  await expect(heading(page)).toHaveText('Integration keys');
  const [active, expired] = [issued(page).getByRole('listitem').first(), issued(page).getByRole('listitem').last()];
  await expect(active).toContainText('Agency dashboard');
  await expect(active).toContainText(/Read only · Created Nov 2, 2026, 9:30\sAM UTC · Expires Jan 31, 2036, 9:30\sAM UTC/);
  await expect(expired).toContainText(/Research · Created Mar 4, 2025, 4:05\sPM UTC · Expired Jun 2, 2025, 4:05\sPM UTC/);
  await expect(expired.getByRole('button')).toHaveCount(0);
});

test('a new key is shown once, hidden until asked, and copied', async ({ page, openAs }) => {
  await clipboard(page, true);
  await openAs('account', '/account/integration-keys');
  await expect(page.getByText('You haven’t issued any integration keys.')).toBeVisible();
  await expect(page.getByText('Connect Ever Works, an MCP client or a REST integration to your research workspace.')).toBeVisible();
  await expect(page.getByLabel('Key name')).toHaveAttribute('placeholder', 'Ever Works reporting');
  await expect(page.getByText('Read projects and stored research evidence.')).toBeVisible();
  await page.getByLabel('Access').selectOption('research');
  await expect(
    page.getByText('Read projects and evidence, submit manual runs, and prepare briefs. Metered runs use the workspace’s allowance.'),
  ).toBeVisible();
  await expect(page.getByLabel('Expires in days')).toHaveValue('90');
  await page.getByLabel('Key name').fill('  Reporting  ');
  await page.getByLabel('Expires in days').fill('30');
  await page.getByRole('button', { name: 'Create key' }).click();
  await expect(page.getByRole('heading', { name: 'Save your new key' })).toBeVisible();
  await expect(page.getByText('This is the only time you can copy the key for')).toContainText('Reporting');
  const field = page.getByLabel('New integration key');
  await expect(field).toHaveAttribute('type', 'password');
  await expect(field).toBeFocused();
  await page.getByRole('button', { name: 'Show key' }).click();
  await expect(field).toHaveAttribute('type', 'text');
  await expect(field).toHaveValue(/^pnl_made_up_/);
  await page.getByRole('button', { name: 'Hide key' }).click();
  await expect(field).toHaveAttribute('type', 'password');
  await page.getByRole('button', { name: 'Copy key' }).click();
  await expect(status(page)).toHaveText('Key copied.');
  expect(await page.evaluate(() => (window as unknown as { copied: string }).copied)).toBe(await field.inputValue());
  await expect(issued(page).getByRole('listitem')).toContainText([/Reporting\s*Research · Created/]);
  await page.getByRole('button', { name: 'Done' }).click();
  await expect(page.getByRole('heading', { name: 'Create an integration key' })).toBeVisible();
  await expect(page.getByLabel('Access')).toHaveValue('read');
});

test('a key the browser will not copy is shown and selected', async ({ page, openAs }) => {
  await clipboard(page, false);
  await openAs('account', '/account/integration-keys');
  await page.getByLabel('Key name').fill('Reporting');
  await page.getByRole('button', { name: 'Create key' }).click();
  await page.getByRole('button', { name: 'Copy key' }).click();
  await expect(status(page)).toHaveText('Copy the selected key using your browser.');
  await expect(page.getByLabel('New integration key')).toHaveAttribute('type', 'text');
  await expect(page.getByLabel('New integration key')).toBeFocused();
  // Leaving the page forgets the key.
  await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
  await expect(page.getByLabel('New integration key')).toHaveCount(0);
});

test('a key needs a name, and an answer without a key is no key', async ({ page, openAs }) => {
  await openAs('account', '/account/integration-keys');
  const name = page.getByLabel('Key name');
  await name.fill('   ');
  await page.getByRole('button', { name: 'Create key' }).click();
  expect(await name.evaluate((input: HTMLInputElement) => input.validationMessage)).toBe('Enter a key name.');
  await page.route('**/api/auth/create-integration-key', (route) => route.fulfill({ status: 201, json: { record: {} } }));
  await name.fill('Reporting');
  await page.getByRole('button', { name: 'Create key' }).click();
  await expect(alert(page)).toHaveText('Could not load or update your integration keys. Try again.');
  await expect(page.getByLabel('New integration key')).toHaveCount(0);
});

test('a key is revoked after a second word, and a cancel keeps it', async ({ page, openAs }) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route('**/api/auth/integration-keys', async (route) => {
    await held;
    await route.continue();
  });
  await openAs('sign-in-methods', '/account/integration-keys');
  await expect(page.getByText('Loading keys…')).toBeVisible();
  release();
  const row = issued(page).getByRole('listitem').first();
  await page.getByRole('button', { name: 'Revoke Agency dashboard' }).click();
  await expect(row).toContainText('Revoking this key stops requests from integrations that use it.');
  await row.getByRole('button', { name: 'Cancel' }).click();
  await expect(row.getByRole('button', { name: 'Revoke Agency dashboard' })).toBeVisible();
  await page.getByRole('button', { name: 'Revoke Agency dashboard' }).click();
  await row.getByRole('button', { name: 'Confirm revocation' }).click();
  await expect(status(page)).toHaveText('Agency dashboard revoked.');
  await expect(row).toContainText(/Revoked \w{3} \d+, \d{4}/);
  await expect(row.getByRole('button')).toHaveCount(0);
});

test('a key list that could not be read is read again', async ({ page, openAs }) => {
  await openAs('failing-read', '/account/integration-keys');
  await expect(alert(page)).toHaveText('Could not load or update your integration keys. Try again.');
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(issued(page).getByRole('listitem')).toHaveCount(2);
});

// One scan for each test: a scan takes long in WebKit.
for (const scheme of ['light', 'dark'] as const) {
  test(`the sign-in methods read well, ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('sign-in-methods', '/account/sign-in');
    await expect(connected(page)).toBeVisible();
    await noSeriousFinding(page);
  });

  test(`the integration keys read well, ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('sign-in-methods', '/account/integration-keys');
    await page.getByRole('button', { name: 'Revoke Agency dashboard' }).click();
    await expect(page.getByRole('button', { name: 'Confirm revocation' })).toBeVisible();
    await noSeriousFinding(page);
  });

  test(`a new key reads well, ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await clipboard(page, true);
    await openAs('account', '/account/integration-keys');
    await page.getByLabel('Key name').fill('Reporting');
    await page.getByRole('button', { name: 'Create key' }).click();
    await page.getByRole('button', { name: 'Copy key' }).click();
    await expect(status(page)).toHaveText('Key copied.');
    await noSeriousFinding(page);
  });
}
