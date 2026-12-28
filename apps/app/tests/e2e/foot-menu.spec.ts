// SPDX-License-Identifier: Apache-2.0
// The menu at the foot of the sidebar, on a narrow screen in the menu over the page: what each person finds in it, how it opens and
// closes, and where the source code is offered.
import { expect, test } from './browser.ts';
import { noSeriousFinding } from './accessibility.ts';
import { footButton, openFootMenu } from './menu.ts';

const address = '/projects/green-bikes/alerts';
const phone = { width: 375, height: 812 };
const source = 'Download source code';
const ofAccounts = ['Sign-in methods', 'Integration keys', 'Team'];
const forEverybody = ['All projects', 'Workspace providers'];

const people = [
  { who: 'an owner with an account', scene: 'account', standing: 'Owner', links: [...forEverybody, ...ofAccounts, 'Settings'], leaves: true },
  { who: 'a person with the access key', scene: 'key', standing: 'Access key', links: [...forEverybody, 'Settings'], leaves: true },
  { who: 'an invited reader', scene: 'invited', standing: 'Viewer', links: [...forEverybody, ...ofAccounts, 'Settings'], leaves: true },
  { who: 'a visitor', scene: 'visitor', standing: 'Without an account', links: forEverybody, leaves: false },
  { who: 'a person in the demo', scene: 'demo', standing: 'Owner', links: [...forEverybody, 'Settings'], leaves: true },
] as const;

for (const { who, scene, standing, links, leaves } of people) {
  test(`${who} finds the pages meant for them, in one order, on every width`, async ({ page, openAs }) => {
    await openAs(scene, address);
    await expect(footButton(page)).toContainText(standing);
    for (const size of [{ width: 1440, height: 900 }, { width: 700, height: 900 }, phone]) {
      await page.setViewportSize(size);
      const menu = await openFootMenu(page);
      await expect(menu.getByRole('link')).toHaveText([...links, 'Preferences', source]);
      await expect(menu.getByRole('button')).toHaveText(['Keyboard shortcuts', ...(leaves ? ['Disconnect'] : [])]);
      await page.keyboard.press('Escape');
      await expect(menu).toBeHidden();
      await expect(footButton(page)).toBeFocused();
    }
  });
}

test('the button names the workspace, and the choice of another stands in the menu', async ({ page, openAs }) => {
  await openAs('invited', address);
  await expect(footButton(page)).toHaveAccessibleName('Account and workspace: Mara Lind’s workspace Viewer');
  const menu = await openFootMenu(page);
  await expect(menu.getByLabel('Workspace', { exact: true })).toHaveAccessibleDescription(
    'You can read this workspace but not change it.',
  );
});

test('a link closes the menu, a click for another tab does not, and a press outside does', async ({ page, openAs }) => {
  await openAs('account', address);
  const menu = await openFootMenu(page);
  const other = page.context().waitForEvent('page');
  await menu.getByRole('link', { name: 'Team' }).click({ modifiers: ['ControlOrMeta'] });
  await (await other).close();
  await expect(menu).toBeVisible();
  await menu.getByRole('link', { name: 'Team' }).click();
  await expect(page).toHaveURL('/account/team');
  await expect(menu).toBeHidden();
  await openFootMenu(page);
  await page.getByRole('heading', { level: 1 }).click();
  await expect(menu).toBeHidden();
});

test('the keys of links work in it, from the first to the last', async ({ page, openAs }) => {
  await openAs('key', address);
  await footButton(page).focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('dialog', { name: /^Account and workspace/ });
  await expect(menu).toBeVisible();
  await menu.getByRole('link', { name: 'Preferences' }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/preferences');
  await expect(menu).toBeHidden();
});

test('in a low window the menu at the foot stays in sight, and opening it moves nothing', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 1440, height: 480 });
  await openAs('account', address);
  await expect(footButton(page)).toBeInViewport({ ratio: 1 });
  const scrolled = () => page.locator('.sidebar').evaluate((sidebar) => sidebar.scrollTop);
  const before = await scrolled();
  // Pressed at its place: the click of the test tool scrolls to where the button would stand without the low window.
  const place = await footButton(page).boundingBox();
  await page.mouse.click((place?.x ?? 0) + 40, (place?.y ?? 0) + 20);
  const menu = page.getByRole('dialog', { name: 'Account and workspace' });
  await expect(menu).toBeVisible();
  expect(await scrolled()).toBe(before);
  await expect(menu.getByRole('link', { name: 'All projects' })).toBeInViewport({ ratio: 1 });
});

test('on a phone the menu leads to a page and signs out', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('account', address);
  await (await openFootMenu(page)).getByRole('link', { name: 'Team' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Team');
  await (await openFootMenu(page)).getByRole('button', { name: 'Disconnect' }).click();
  await expect(page.locator('.login-form')).toBeVisible();
});

test('the source is offered in the menu and on the sign-in card, and nowhere when the server has none', async ({ page, openAs }) => {
  await openAs('account', address);
  await expect(page.getByRole('banner').getByRole('link', { name: source })).toHaveCount(0);
  await (await openFootMenu(page)).getByRole('button', { name: 'Disconnect' }).click();
  await expect(page.locator('.login-form').getByRole('link', { name: source })).toHaveAttribute('download', '');

  await page.route('**/api/boot', async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ response: answer, json: { ...(await answer.json()), sourceOffer: false } });
  });
  await openAs('visitor', address);
  const menu = await openFootMenu(page);
  await expect(menu.getByRole('link')).toHaveText([...forEverybody, 'Preferences']);
  await expect(menu.getByRole('list')).toHaveCount(1);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`the open menu has no serious accessibility finding in ${colorScheme}, wide and on a phone`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('invited', address);
    for (const size of [{ width: 1440, height: 900 }, phone]) {
      await page.setViewportSize(size);
      await openFootMenu(page);
      await noSeriousFinding(page);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
    }
  });
}
