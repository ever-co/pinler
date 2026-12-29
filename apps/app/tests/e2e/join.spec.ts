// SPDX-License-Identifier: Apache-2.0
// The page an invitation link opens: for an account, for nobody, for a visitor and for the holder of a key, with a link
// that is open, spent, lost on the way or for a workspace the person is in already.
import type { Page } from '@playwright/test';
import { knownPassword } from '../stand-in/identity.ts';
import {
  coOwnerInvitation,
  lostInvitation,
  openInvitation,
  ownInvitation,
  spentInvitation,
  unansweredInvitation,
} from '../stand-in/people.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { expectWorkspace, workspaceChoice } from './menu.ts';

const linkOf = (token: string) => `/join#${token}`;
const panel = (page: Page) => page.locator('.login-form');
const title = (page: Page) => panel(page).getByRole('heading', { level: 2 });
const joinButton = (page: Page) => panel(page).getByRole('button', { name: 'Join workspace' });
const kept = (page: Page) => page.evaluate(() => localStorage.getItem('pinler.invitation'));
const fact = (page: Page, label: string) =>
  panel(page).locator('dl > div').filter({ has: page.getByText(label, { exact: true }) }).locator('dd');

/** Every address and every body the page sends, to look for the token in. */
function sentBy(page: Page) {
  const calls: { url: string; body: string }[] = [];
  page.on('request', (request) => calls.push({ url: request.url(), body: request.postData() ?? '' }));
  return calls;
}

async function signIn(page: Page) {
  await page.getByLabel('Email address').fill('ana@example.com');
  await page.getByLabel('Password', { exact: true }).fill(knownPassword);
  await page.getByRole('button', { name: 'Sign in', exact: true }).click();
}

test('a person with an account reads what the link offers and joins', async ({ page, openAs }) => {
  const calls = sentBy(page);
  await openAs('account', linkOf(openInvitation));
  await expect(page).toHaveURL('/join');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Join a workspace');
  await expect(title(page)).toHaveText('Mara Lind invited you');
  await expect(panel(page)).toContainText(
    'Join Mara Lind’s workspace as viewer. Reads projects, research and content. Changes nothing.',
  );
  await expect(panel(page)).toContainText(
    'You keep your own workspace. Switch between them in the menu at the foot of the sidebar.',
  );
  await expect(panel(page).locator('dl > div')).toHaveCount(2);
  await expect(fact(page, 'Invited by')).toContainText('Mara Lind');
  await expect(fact(page, 'Invited by')).toContainText('mara@example.com');
  await expect(fact(page, 'You join as')).toContainText('ines@example.com');
  expect(await kept(page), 'nothing waits in the browser of somebody who is signed in').toBeNull();
  await joinButton(page).click();
  await expect(page).toHaveURL('/');
  await expectWorkspace(page, 'user:mara');
  expect(await kept(page)).toBeNull();
  // The token is in the body of the two calls that need it, and in no address.
  expect(calls.filter(({ url }) => url.includes(openInvitation))).toEqual([]);
  const told = calls.filter(({ body }) => body.includes(openInvitation)).map(({ url }) => new URL(url).pathname);
  expect(told).toEqual(['/api/v1/invitations/preview', '/api/v1/invitations/accept']);
});

test('the offer names the inviter and the owner by address when they are two people', async ({ page, openAs }) => {
  await openAs('account', linkOf(coOwnerInvitation));
  await expect(title(page)).toHaveText('Tom Becker invited you');
  await expect(fact(page, 'Invited by')).toContainText('Tom Becker');
  await expect(fact(page, 'Invited by')).toContainText('tom@example.com');
  await expect(fact(page, 'Workspace of')).toContainText('Mara Lind');
  await expect(fact(page, 'Workspace of')).toContainText('mara@example.com');
});

test('a person with several accounts signs in with another one, and the link waits', async ({ page, openAs }) => {
  await openAs('several-accounts', linkOf(openInvitation));
  await panel(page).getByRole('button', { name: 'Use another account' }).click();
  await expect(title(page)).toHaveText('Sign in to your workspace');
  await expect(page).toHaveURL('/join');
  await signIn(page);
  await expect(title(page)).toHaveText('Mara Lind invited you');
});

test('a page that another tab overtook reads the offer again before anybody joins', async ({ page, openAs }) => {
  await openAs('two-workspaces', linkOf(openInvitation));
  await expect(title(page)).toHaveText('Mara Lind invited you');
  const other = await page.context().newPage();
  await other.goto('/projects/new');
  await (await workspaceChoice(other)).selectOption('Mara Lind’s workspace');
  await expect(other).toHaveURL('/');
  await expectWorkspace(other, 'user:mara');
  await other.close();
  await joinButton(page).click();
  await expect(panel(page).getByRole('alert')).toHaveText('This browser works in another workspace now. Load the page again.');
  await panel(page).getByRole('button', { name: 'Load the page again' }).click();
  await expect(title(page)).toHaveText('Mara Lind invited you');
  await expect(joinButton(page)).toBeEnabled();
});

test('the link waits while a person without a session signs in', async ({ page, openAs }) => {
  const calls = sentBy(page);
  await openAs('passwords', linkOf(openInvitation));
  await expect(title(page)).toHaveText('Sign in to your workspace');
  await expect(page).toHaveURL('/join');
  await signIn(page);
  await expect(title(page)).toHaveText('Mara Lind invited you');
  const signInCall = calls.find(({ url }) => url.endsWith('/api/auth/sign-in/email'));
  expect(signInCall?.body).toContain('"callbackURL":"/join"');
  expect(signInCall?.body).not.toContain(openInvitation);
});

test('a link that was copied badly leaves the address before a sign-in sends it on', async ({ page, openAs }) => {
  const calls = sentBy(page);
  await openAs('passwords', `${linkOf(openInvitation)}.`);
  await expect(title(page)).toHaveText('Sign in to your workspace');
  await signIn(page);
  await expect(title(page)).toHaveText('No invitation found');
  expect(calls.filter(({ url, body }) => (url + body).includes(openInvitation))).toEqual([]);
});

test('a visitor reads that they sign up first, and the link is there afterwards', async ({ page, openAs }) => {
  await openAs('visitor-door', linkOf(openInvitation));
  await expect(title(page)).toHaveText('Invitation');
  await expect(panel(page)).toContainText('Sign up to join a workspace.');
  await expect(joinButton(page)).toHaveCount(0);
  await panel(page).getByRole('link', { name: 'Sign up' }).click();
  await expect(title(page)).toHaveText('Create an account');
  await panel(page).getByRole('button', { name: 'Back to sign in' }).click();
  await signIn(page);
  await expect(title(page)).toHaveText('Mara Lind invited you');
  await joinButton(page).click();
  await expect(page).toHaveURL('/');
  await expectWorkspace(page, 'user:mara');
});

test('the holder of a workspace key signs in with an account first', async ({ page, openAs }) => {
  await openAs('key', linkOf(openInvitation));
  await expect(title(page)).toHaveText('Connect to your workspace');
  expect(JSON.parse((await kept(page)) ?? '{}')).toMatchObject({ token: openInvitation });
});

test('a spent link says so in the words of the server and is forgotten', async ({ page, openAs }) => {
  await openAs('account', linkOf(spentInvitation));
  await expect(title(page)).toHaveText('This invitation cannot be used');
  await expect(panel(page).getByRole('alert')).toHaveText(
    'This invitation link is no longer valid. Ask the person who sent it for a new one.',
  );
  await expect(panel(page).getByRole('button')).toHaveCount(0);
  await page.reload();
  await expect(title(page)).toHaveText('No invitation found');
  await panel(page).getByRole('link', { name: 'Open your workspace' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
});

test('a person who is in the workspace already reads that after the click', async ({ page, openAs }) => {
  await openAs('account', linkOf(ownInvitation));
  await joinButton(page).click();
  await expect(panel(page).getByRole('alert')).toHaveText('You are already a member of this workspace.');
  expect(await kept(page)).toBeNull();
});

test('an answer that was lost leaves the link, and trying again reads it', async ({ page, openAs }) => {
  await openAs('account', linkOf(lostInvitation));
  await expect(panel(page).getByRole('alert')).toHaveText('Pinler could not read this invitation. Try again in a moment.');
  await panel(page).getByRole('button', { name: 'Try again' }).click();
  await expect(title(page)).toHaveText('Mara Lind invited you');
});

test('whoever joined and never got the answer tries again and is in', async ({ page, openAs }) => {
  await openAs('account', linkOf(unansweredInvitation));
  await joinButton(page).click();
  await expect(panel(page).getByRole('alert')).toHaveText(
    'Pinler did not answer. You may have joined already. Try again in a moment.',
  );
  await panel(page).getByRole('button', { name: 'Try again' }).click();
  await expect(page).toHaveURL('/');
  await expectWorkspace(page, 'user:mara');
});

test('a person who does not want to join now keeps nothing of the link', async ({ page, openAs }) => {
  await openAs('account', linkOf(openInvitation));
  await panel(page).getByRole('link', { name: 'Not now' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
  await expect(await workspaceChoice(page)).toHaveCount(0);
  expect(await kept(page)).toBeNull();
});

test('a new link pasted over a spent one opens without a reload', async ({ page, openAs }) => {
  await openAs('account', linkOf(spentInvitation));
  await expect(title(page)).toHaveText('This invitation cannot be used');
  await page.evaluate((fragment) => {
    window.location.hash = fragment;
  }, openInvitation);
  await expect(title(page)).toHaveText('Mara Lind invited you');
  await expect(page).toHaveURL('/join');
});

test('an installation on a computer of its own has no invitations', async ({ page, openAs }) => {
  await openAs('launch', linkOf(openInvitation));
  await expect(title(page)).toHaveText('No invitation found');
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`each state passes the scan in ${colorScheme}, wide and on a phone`, async ({ page, openAs }, testInfo) => {
    test.slow();
    await page.emulateMedia({ colorScheme });
    const states = [
      ['offer', 'account', openInvitation, 'Mara Lind invited you'],
      ['co-owner', 'account', coOwnerInvitation, 'Tom Becker invited you'],
      ['visitor', 'visitor-door', openInvitation, 'Invitation'],
      ['refused', 'account', spentInvitation, 'This invitation cannot be used'],
    ] as const;
    for (const [name, scene, token, heading] of states) {
      await page.goto('about:blank');
      await openAs(scene, linkOf(token));
      await expect(title(page)).toHaveText(heading);
      for (const size of [{ width: 1440, height: 900 }, { width: 375, height: 812 }]) {
        await page.setViewportSize(size);
        const width = await page.evaluate(() => document.documentElement.scrollWidth);
        expect(width).toBeLessThanOrEqual(size.width);
        await noSeriousFinding(page);
        await page.screenshot({ path: testInfo.outputPath(`join-${name}-${colorScheme}-${size.width}.png`), fullPage: true });
      }
    }
  });
}
