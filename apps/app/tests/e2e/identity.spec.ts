// SPDX-License-Identifier: Apache-2.0
// The sign-in card and the page that sets a new password, against the stand-in's sign-in calls.
import type { Page } from '@playwright/test';
import { busyToken, knownPassword, resetToken } from '../stand-in/identity.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const card = (page: Page) => page.locator('.login-form');
const title = (page: Page) => page.locator('#login-heading');

test('a workspace key signs in at the address the person asked for', async ({ page, openAs }) => {
  const address = '/projects/green-bikes/runs/run-7?from=mail#brief-2';
  await openAs('nobody', address);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Research workspace');
  await expect(page.locator('.login-intro')).toContainText('Search and answer intelligence');
  await expect(page.locator('.login-intro')).toContainText(
    'Investigate rankings, inspect citations, and prepare evidence-backed plans for your site.',
  );
  await expect(title(page)).toHaveText('Connect to your workspace');
  await expect(card(page)).toContainText('Use the access key issued by your Pinler administrator.');
  await page.getByLabel('Workspace access key').fill('pk_made_up_key_of_forty_characters_00000');
  await page.getByRole('button', { name: 'Connect' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Run evidence');
  await expect(page).toHaveURL(address);
});

test('a page for print signs in with a key and comes back to the same address', async ({ page, openAs }) => {
  const address = '/fixture/print/7?copy=2#part-3';
  await openAs('nobody', address);
  await page.getByLabel('Workspace access key').fill('pk_made_up_key_of_forty_characters_00000');
  await page.getByRole('button', { name: 'Connect' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('A page on its own');
  await expect(page).toHaveURL(address);
});

test('a password signs in, and a wrong one is told in the words of the server', async ({ page, openAs }) => {
  await openAs('passwords', '/projects/harbor-cafe/alerts');
  await expect(title(page)).toHaveText('Sign in to your workspace');
  await page.getByLabel('Email address').fill('ana@example.com');
  await expect(page.getByLabel('Password')).toHaveAttribute('autocomplete', 'current-password');
  await page.getByLabel('Password').fill('not the password');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Invalid email or password');
  await page.getByLabel('Password').fill(knownPassword);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alerts');
  await expect(page).toHaveURL('/projects/harbor-cafe/alerts');
});

test('an address that is not proven yet is sent to its mailbox', async ({ page, openAs }) => {
  await openAs('passwords');
  await page.getByLabel('Email address').fill('una@example.com');
  await page.getByLabel('Password').fill(knownPassword);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(title(page)).toHaveText('Check your inbox');
  await expect(page.getByRole('status')).toHaveText('Check your inbox for the link to verify your email address.');
});

// A new account, a mail link and a forgotten password only say that a mail may come, each in a test of its own.
test('a new account only says that a mail may come', async ({ page, openAs }) => {
  await openAs('passwords');
  await page.getByRole('button', { name: 'Create an account' }).click();
  await expect(title(page)).toHaveText('Create an account');
  await expect(title(page)).toBeFocused();
  await page.getByLabel('Name').fill('Ana Lima');
  await page.getByLabel('Email address').fill('ana@example.com');
  await expect(page.getByLabel('Password')).toHaveAttribute('autocomplete', 'new-password');
  await page.getByLabel('Password').fill('a new password');
  // The address has an account: the card says the same as for a new one.
  await page.getByRole('button', { name: 'Create account' }).click();
  await expect(page.getByRole('status')).toHaveText('If this address can be registered, you’ll receive an email to verify it.');
});

test('a forgotten password only says that a mail may come', async ({ page, openAs }) => {
  await openAs('passwords');
  await page.getByLabel('Email address').fill('ana@example.com');
  await page.getByRole('button', { name: 'Forgot password?' }).click();
  await expect(title(page)).toHaveText('Reset your password');
  // The address typed before is still there.
  await expect(page.getByLabel('Email address')).toHaveValue('ana@example.com');
  await page.getByRole('button', { name: 'Send reset link' }).click();
  await expect(page.getByRole('status')).toHaveText('If an account uses this address, you’ll receive a password reset link.');
});

test('a mail link only says that a mail may come', async ({ page, openAs }) => {
  await openAs('passwords');
  await page.getByLabel('Email address').fill('ana@example.com');
  await page.getByRole('button', { name: 'Email me a sign-in link' }).click();
  await expect(title(page)).toHaveText('Email me a sign-in link');
  await page.getByRole('button', { name: 'Send sign-in link' }).click();
  await expect(page.getByRole('status')).toHaveText('If this address can sign in, you’ll receive a sign-in link.');
  await page.getByRole('button', { name: 'Back to sign in' }).click();
  await expect(title(page)).toHaveText('Sign in to your workspace');
});

test('a refusal without words is told in the words of the card', async ({ page, openAs }) => {
  await openAs('passwords');
  await page.getByRole('button', { name: 'Email me a sign-in link' }).click();
  await page.getByLabel('Email address').fill('quiet@example.com');
  await page.getByRole('button', { name: 'Send sign-in link' }).click();
  await expect(page.getByRole('alert')).toHaveText('The request could not be completed.');
  await expect(title(page)).toHaveText('Email me a sign-in link');
});

test('the card names what a person agrees to', async ({ page, openAs }) => {
  await openAs('passwords');
  const terms = page.getByRole('link', { name: 'Terms', exact: true });
  await expect(terms).toHaveAttribute('href', 'https://example.com/terms');
  await expect(terms).toHaveAttribute('target', '_blank');
});

test('a link from the website opens the form of a new account', async ({ page, openAs }) => {
  await openAs('passwords', '/?mode=signup');
  await expect(title(page)).toHaveText('Create an account');
});

test('a link from the website opens Ever ID at once', async ({ page, openAs }) => {
  await openAs('providers', '/?provider=ever-id');
  await expect(page.getByRole('alert')).toHaveText('Provider not found');
});

test('a failed return from a provider says what to do', async ({ page, openAs }) => {
  const failed =
    'Sign-in could not be completed. Try a method you already use. To connect another provider, open Sign-in methods in your workspace.';
  await openAs('providers', '/?error=sign_in_failed');
  await expect(page.getByRole('alert')).toHaveText(failed);
  // The error page of the server leads here with its own mark.
  await page.goto('/?authError=1');
  await expect(page.getByRole('alert')).toHaveText(failed);
});

test('the providers come first, and the card opens no address a browser should not go to', async ({ page, openAs }) => {
  await openAs('providers');
  await expect(page.getByRole('button', { name: 'Sign in with Ever ID' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Create your Ever ID' })).toBeVisible();
  await expect(card(page)).toContainText('or sign in with email');
  await page.getByRole('button', { name: 'Sign in with GitHub' }).click();
  await expect(page.getByRole('alert')).toHaveText('The sign-in provider returned an invalid address.');
  await expect(page).toHaveURL('/');
});

test('the demo opens the workspace of a role', async ({ page, openAs }) => {
  await openAs('demo-door');
  await expect(title(page)).toHaveText('Open the demo');
  await expect(card(page)).toContainText(
    'Choose a role to open its workspace. Every site and answer in it is invented, and the data is replaced every 6 hours.',
  );
  await expect(page.getByRole('button', { name: /^Owner/ })).toContainText('Every setting and every project of the workspace.');
  await page.getByRole('button', { name: 'Use a workspace access key' }).click();
  await expect(title(page)).toHaveText('Connect to your workspace');
  await page.getByRole('button', { name: 'Back to the demo roles' }).click();
  await page.getByRole('button', { name: /^Editor/ }).click();
  await expect(page.locator('.sidebar')).toBeVisible();
  await expect(page.getByRole('region', { name: 'Demo workspace' })).toContainText(
    'You are the Editor. Every site, answer and report here is invented and is replaced every 6 hours.',
  );
});

test('a new password is set once with the token of the mail, which then leaves the address', async ({ page, openAs }) => {
  await openAs('nobody', `/reset-password?token=${resetToken}`);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Reset your password');
  await page.getByLabel('New password', { exact: true }).fill('chosen at last');
  await page.getByLabel('Confirm new password').fill('chosen at least');
  await page.getByRole('button', { name: 'Update password' }).click();
  await expect(page.getByRole('alert')).toHaveText('The passwords must match.');
  await page.getByLabel('Confirm new password').fill('chosen at last');
  await page.getByRole('button', { name: 'Update password' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Password updated');
  await expect(page.getByRole('status')).toHaveText('Sign in with your new password.');
  await expect(page).toHaveURL('/reset-password');
});

test('a short password, a spent link and too many tries are told apart', async ({ page, openAs }) => {
  await openAs('nobody', `/reset-password?token=${busyToken}`);
  // The form itself refuses a password shorter than the server takes.
  await expect(page.getByLabel('New password', { exact: true })).toHaveAttribute('minlength', '12');
  await page.getByLabel('New password', { exact: true }).fill('chosen at last');
  await page.getByLabel('Confirm new password').fill('chosen at last');
  await page.getByRole('button', { name: 'Update password' }).click();
  await expect(page.getByRole('alert')).toHaveText('Too many requests. Please try again later.');
});

test('a spent or missing token is told to ask for a new link', async ({ page, openAs }) => {
  await openAs('nobody', '/reset-password?token=spent-token-0002');
  await page.getByLabel('New password', { exact: true }).fill('chosen at last');
  await page.getByLabel('Confirm new password').fill('chosen at last');
  await page.getByRole('button', { name: 'Update password' }).click();
  await expect(page.getByRole('alert')).toHaveText(
    'Could not reset your password. This link may have expired. Request a new link from sign-in.',
  );
  await page.goto('/reset-password?error=INVALID_TOKEN');
  await expect(page.getByRole('alert')).toHaveText('This reset link is incomplete or expired. Request a new link from sign-in.');
  await page.getByRole('link', { name: 'Back to sign in' }).click();
  await expect(title(page)).toHaveText('Connect to your workspace');
});

// One scan for each test: a scan takes long in WebKit, and three of them in one test outlast its time on a busy machine.
for (const scheme of ['light', 'dark'] as const) {
  test(`the card reads well, ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('providers');
    await expect(page.getByRole('button', { name: 'Sign in with Ever ID' })).toBeVisible();
    await noSeriousFinding(page);
  });

  test(`the card that asks for an address reads well, ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('providers');
    await page.getByRole('button', { name: 'Forgot password?' }).click();
    await expect(title(page)).toHaveText('Reset your password');
    await noSeriousFinding(page);
  });

  test(`the reset page reads well, ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('nobody', `/reset-password?token=${resetToken}`);
    await expect(page.getByLabel('Confirm new password')).toBeVisible();
    await noSeriousFinding(page);
  });
}
