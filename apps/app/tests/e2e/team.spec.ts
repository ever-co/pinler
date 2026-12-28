// SPDX-License-Identifier: Apache-2.0
// The team page against the stand-in's people: what an owner does there, what a viewer sees, and leaving.
import type { Page } from '@playwright/test';
import { openInvitation } from '../stand-in/people.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const people = (page: Page) => page.getByRole('list', { name: /^People in / });
const invitations = (page: Page) => page.getByRole('list', { name: 'Invitations' });
const row = (page: Page, words: string) => people(page).getByRole('listitem').filter({ hasText: words });
const notice = (page: Page) => page.getByRole('main').locator('p.notice');
const alert = (page: Page) => page.getByRole('main').getByRole('alert');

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

test('an owner sees who works here and the invitations in each state', async ({ page, openAs }) => {
  await openAs('team', '/account/team');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Team');
  await expect(page.getByRole('heading', { name: 'People in your workspace' })).toBeVisible();
  await expect(people(page).getByRole('listitem')).toHaveCount(3);
  await expect(row(page, 'Ines Roth')).toContainText('(you)');
  await expect(row(page, 'Ines Roth')).toContainText('Owner');
  await expect(row(page, 'Ines Roth').getByRole('button')).toHaveCount(0);
  await expect(page.getByLabel('Role of Tom Becker')).toHaveValue('viewer');
  await expect(page.getByLabel('Role of kim@example.com')).toHaveValue('editor');
  await expect(page.getByText('kim@example.com', { exact: true })).toHaveCount(1);
  const sent = invitations(page).getByRole('listitem');
  await expect(sent).toHaveCount(4);
  await expect(sent.nth(0)).toContainText(
    /Waiting · Created Nov 2, 2026, 9:30\sAM UTC by ines@example\.com · Expires Nov 9, 2036, 9:30\sAM UTC/,
  );
  await expect(sent.nth(1)).toContainText(/Used · .* · Used Nov 3, 2026, 8:15\sAM UTC by tom@example\.com/);
  await expect(sent.nth(2)).toContainText(/Revoked · Created/);
  await expect(sent.nth(3)).toContainText(/Expired · .* · Expired Oct 8, 2026, 9:30\sAM UTC/);
  await expect(invitations(page).getByRole('button')).toHaveText(['Revoke']);
});

test('an invitation link is shown once and copied', async ({ page, openAs }) => {
  await clipboard(page, true);
  await openAs('account', '/account/team');
  await expect(page.getByText('You haven’t invited anyone yet.')).toBeVisible();
  const role = page.getByRole('combobox', { name: 'Role', exact: true });
  await expect(role).toHaveValue('editor');
  await expect(page.getByText('Changes everything in the workspace except its people, provider keys and connected accounts.')).toBeVisible();
  await role.selectOption('owner');
  await expect(page.getByText('Also invites and removes people and manages provider keys and connected accounts.')).toBeVisible();
  await role.selectOption('viewer');
  await page.getByRole('button', { name: 'Create invitation link' }).click();
  await expect(page.getByRole('heading', { name: 'Send this link' })).toBeVisible();
  await expect(page.getByText('This is the only time Pinler shows it.')).toContainText(/joins as viewer, once, until .* UTC\.$/);
  const link = `${new URL(page.url()).origin}/join#${openInvitation}`;
  await expect(page.getByLabel('Invitation link')).toHaveValue(link);
  await page.getByRole('button', { name: 'Copy link' }).click();
  await expect(page.getByText('Link copied.')).toBeVisible();
  expect(await page.evaluate(() => (window as Window & { copied?: string }).copied)).toBe(link);
  await page.getByRole('button', { name: 'Done' }).click();
  await expect(page.getByLabel('Invitation link')).toHaveCount(0);
  await expect(invitations(page).getByRole('listitem')).toContainText(['Waiting']);
  // Nothing of the page keeps it.
  const everything = await page.evaluate(() => document.documentElement.outerHTML + JSON.stringify({ ...localStorage, ...sessionStorage }));
  expect(everything).not.toContain(openInvitation);
});

test('a link the browser may not copy is selected to copy by hand', async ({ page, openAs }) => {
  await clipboard(page, false);
  await openAs('account', '/account/team');
  await page.getByRole('button', { name: 'Create invitation link' }).click();
  await page.getByRole('button', { name: 'Copy link' }).click();
  await expect(page.getByText('Copy the selected link using your browser.')).toBeVisible();
  await expect(page.getByLabel('Invitation link')).toBeFocused();
});

test('an owner revokes a link, changes a role and takes somebody out', async ({ page, openAs }) => {
  await openAs('team', '/account/team');
  await invitations(page).getByRole('button', { name: 'Revoke the invitation as owner' }).click();
  await expect(notice(page)).toHaveText('Invitation revoked. Its link no longer works.');
  await expect(invitations(page).getByRole('button')).toHaveCount(0);
  await page.getByLabel('Role of Tom Becker').selectOption('editor');
  await expect(notice(page)).toHaveText('Tom Becker is now editor.');
  await expect(page.getByLabel('Role of Tom Becker')).toHaveValue('editor');

  const removal = page.getByRole('button', { name: 'Remove Tom Becker' });
  await removal.click();
  await expect(row(page, 'Tom Becker')).toContainText(
    'Tom Becker loses access to every project in this workspace. Keys and accounts they connected stay in use and go on ' +
      'costing them. To stop that, disconnect them under Connections first.',
  );
  await expect(page.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(row(page, 'Tom Becker')).toContainText('tom@example.com');
  await expect(removal).toBeFocused();
  await removal.click();
  await page.getByRole('button', { name: 'Confirm: remove' }).click();
  await expect(notice(page)).toHaveText('Tom Becker no longer has access.');
  await expect(people(page).getByRole('listitem')).toHaveCount(2);
});

test('an owner who revokes a link somebody just used reads who joined and takes them out', async ({ page, openAs }) => {
  await openAs('team-somebody-joins', '/account/team');
  await expect(people(page).getByRole('listitem')).toHaveCount(3);
  await invitations(page).getByRole('button', { name: 'Revoke the invitation as owner' }).click();
  await expect(notice(page)).toHaveText(
    'Not revoked: uma@example.com had already joined with this link as owner. To take them out, choose Remove beside them in ' +
      'the list of people.',
  );
  await expect(invitations(page).getByRole('listitem').first()).toContainText(/Used .* by uma@example\.com/);
  await expect(row(page, 'Uma Hart')).toContainText('uma@example.com');
  await page.getByRole('button', { name: 'Remove Uma Hart' }).click();
  await page.getByRole('button', { name: 'Confirm: remove' }).click();
  await expect(notice(page)).toHaveText('Uma Hart no longer has access.');
  await expect(people(page).getByRole('listitem')).toHaveCount(3);
});

test('a refused change says why and leaves the role as it is', async ({ page, openAs }) => {
  const refusal = { status: 403, code: 'owner_required', message: 'Only an owner of this workspace can manage its members.' };
  await page.route('**/api/v1/workspace/members/tom', (route) => route.fulfill({ status: 403, json: refusal }));
  await openAs('team', '/account/team');
  await page.getByLabel('Role of Tom Becker').selectOption('editor');
  await expect(alert(page)).toHaveText(refusal.message);
  await expect(page.getByLabel('Role of Tom Becker')).toHaveValue('viewer');
});

test('whoever is no owner any more reads that and sees the page of a member', async ({ page, openAs }) => {
  await openAs('team', '/account/team');
  await expect(page.getByRole('heading', { name: 'Invitations' })).toBeVisible();
  // Another owner lowers this person while the page is open.
  const refusal = { status: 403, code: 'owner_required', message: 'Only an owner of this workspace can manage its members.' };
  await page.route('**/api/v1/workspace/members/tom', (route) => route.fulfill({ status: 403, json: refusal }));
  await page.route('**/api/workspace', async (route) => {
    const answer = await route.fetch();
    const choice = (await answer.json()) as { workspaces: { role: string }[] };
    for (const one of choice.workspaces) one.role = 'editor';
    await route.fulfill({ response: answer, json: choice });
  });
  await page.getByLabel('Role of Tom Becker').selectOption('editor');
  await expect(alert(page)).toHaveText(refusal.message);
  await expect(page.getByText('Only an owner of this workspace can invite people or change roles.')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Invitations' })).toHaveCount(0);
  await expect(people(page).getByRole('combobox')).toHaveCount(0);
});

test('a person becomes an owner after a second question only', async ({ page, openAs }) => {
  const changes: string[] = [];
  page.on('request', (request) => {
    if (request.method() === 'PATCH') changes.push(request.postData() ?? '');
  });
  await openAs('team', '/account/team');
  const role = page.getByLabel('Role of Tom Becker');
  await role.selectOption('owner');
  await expect(row(page, 'Tom Becker')).toContainText('Tom Becker will invite and remove people, change roles,');
  await expect(page.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(role).toHaveValue('viewer');
  await expect(role).toBeFocused();
  expect(changes).toEqual([]);
  await role.selectOption('owner');
  await page.getByRole('button', { name: 'Confirm: make owner' }).click();
  await expect(notice(page)).toHaveText('Tom Becker is now owner.');
  await expect(role).toHaveValue('owner');
  expect(changes).toEqual(['{"role":"owner"}']);
});

test('an owner who lowers themselves reads that only another owner can undo it', async ({ page, openAs }) => {
  await openAs('co-owner', '/account/team');
  await page.getByLabel('Role of Ines Roth').selectOption('editor');
  await expect(row(page, 'Ines Roth')).toContainText('Only another owner can give it back.');
  await page.getByRole('button', { name: 'Confirm: change my role' }).click();
  await expect(notice(page)).toHaveText('Ines Roth is now editor.');
  await expect(people(page).getByRole('combobox')).toHaveCount(0);
});

test('a key pressed on a closed list of roles changes nothing', async ({ page, openAs }) => {
  const changes: string[] = [];
  page.on('request', (request) => {
    if (request.method() === 'PATCH') changes.push(request.url());
  });
  await openAs('team', '/account/team');
  const role = page.getByLabel('Role of Tom Becker');
  for (const key of ['ArrowDown', 'ArrowUp', 'End', 'o']) {
    await role.focus();
    await page.keyboard.press(key);
    await page.keyboard.press('Escape');
    await expect(role).toHaveValue('viewer');
  }
  await expect(page.getByRole('button', { name: 'Cancel' })).toHaveCount(0);
  expect(changes).toEqual([]);
});

test('a viewer sees the people, changes nothing and may leave', async ({ page, openAs }) => {
  const calls: string[] = [];
  page.on('request', (request) => calls.push(`${request.method()} ${new URL(request.url()).pathname}`));
  await openAs('invited', '/account/team');
  await expect(page.getByRole('heading', { name: 'People in Mara Lind’s workspace' })).toBeVisible();
  await expect(page.getByText('Only an owner of this workspace can invite people or change roles.')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Invite someone' })).toHaveCount(0);
  await expect(page.getByRole('heading', { name: 'Invitations' })).toHaveCount(0);
  await expect(people(page).getByRole('combobox')).toHaveCount(0);
  await expect(people(page).getByRole('button')).toHaveText(['Leave workspace']);
  await page.getByRole('button', { name: 'Leave workspace' }).click();
  await expect(row(page, 'Ines Roth')).toContainText(
    'You lose access to every project in this workspace until someone invites you again. Keys and accounts you connected ' +
      'stay in use and go on costing you. To stop that, disconnect them under Connections first.',
  );
  await page.getByRole('button', { name: 'Confirm: leave workspace' }).click();
  await expect(page).toHaveURL('/');
  expect(calls).toContain('DELETE /api/v1/workspace/members/ines');
  // Only an owner may read the invitations, so nobody else asks for them.
  expect(calls).not.toContain('GET /api/v1/workspace/invitations');
});

/** Answers the calls of `address` with a failure, once `release` lets them go, until `mend` is called. */
async function failing(page: Page, address: RegExp) {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  let isMended = false;
  await page.route(address, async (route) => {
    if (isMended) return route.continue();
    await held;
    return route.fulfill({ status: 503, json: {} });
  });
  const mend = () => {
    isMended = true;
  };
  return { release: () => release(), mend };
}

test('each list says when it is read and when that failed', async ({ page, openAs }) => {
  const lists = await failing(page, /\/api\/v1\/workspace\/(members|invitations)$/);
  await openAs('team', '/account/team');
  await expect(page.getByText('Loading people…')).toBeVisible();
  await expect(page.getByText('Loading invitations…')).toBeVisible();
  lists.release();
  await expect(alert(page)).toHaveText([
    /^The people in this workspace could not be loaded\. Try again$/,
    /^The invitations could not be loaded\. Try again$/,
  ]);
  lists.mend();
  await alert(page).first().getByRole('button').click();
  await expect(people(page).getByRole('listitem')).toHaveCount(3);
  await alert(page).getByRole('button').click();
  await expect(invitations(page).getByRole('listitem')).toHaveCount(4);
  await expect(alert(page)).toHaveCount(0);
});

test('a list of workspaces that could not be read says so', async ({ page, openAs }) => {
  const list = await failing(page, /\/api\/workspace$/);
  await openAs('team', '/account/team');
  await expect(page.getByText('Loading your workspace…')).toBeVisible();
  list.release();
  await expect(alert(page)).toHaveText(/^Your workspaces could not be loaded\. Try again$/);
  list.mend();
  await alert(page).getByRole('button').click();
  await expect(people(page).getByRole('listitem')).toHaveCount(3);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`the team passes the scan in ${colorScheme}, wide and on a phone`, async ({ page, openAs }, testInfo) => {
    test.slow();
    await page.emulateMedia({ colorScheme });
    const shoot = async (name: string) => {
      for (const size of [{ width: 1440, height: 1000 }, { width: 375, height: 812 }]) {
        await page.setViewportSize(size);
        const width = await page.evaluate(() => document.documentElement.scrollWidth);
        expect(width).toBeLessThanOrEqual(size.width);
        await noSeriousFinding(page);
        await page.screenshot({ path: testInfo.outputPath(`team-${name}-${colorScheme}-${size.width}.png`), fullPage: true });
      }
    };
    await openAs('team', '/account/team');
    await expect(people(page).getByRole('listitem')).toHaveCount(3);
    await shoot('owner');
    await page.getByRole('button', { name: 'Create invitation link' }).click();
    await page.getByRole('button', { name: 'Remove Tom Becker' }).click();
    await expect(page.getByLabel('Invitation link')).toBeVisible();
    await shoot('link');
    await page.getByRole('button', { name: 'Cancel' }).click();
    await page.getByLabel('Role of Tom Becker').selectOption('owner');
    await expect(page.getByRole('button', { name: 'Confirm: make owner' })).toBeVisible();
    await shoot('make-owner');
    await openAs('invited', '/account/team');
    await expect(people(page).getByRole('listitem')).toHaveCount(2);
    await shoot('viewer');
  });
}
