// SPDX-License-Identifier: Apache-2.0
// The frame up to 800 px: one row with the open area, the search and Ever SI, and the menu that opens over the page.
import { chromium, type Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { enterScene, expect, test } from './browser.ts';
import { footButton, menuButton, openMenu, openPage, projectMenu } from './menu.ts';

const project = '/projects/harbor-cafe';
const phone = { width: 375, height: 812 };
const narrow = [{ width: 320, height: 700 }, phone, { width: 700, height: 900 }, { width: 800, height: 900 }];
// "Tools and set-up" starts folded, here as beside the page.
const areas = [
  'Home', 'Alerts', 'Reports', 'Research', 'AI answers', 'Search and visits', 'Site health', 'Content', 'Mentions', 'Submissions', 'Press',
];

const menuOf = (page: Page) => page.getByRole('dialog', { name: 'Menu', exact: true });
const rowOf = (page: Page) => page.getByRole('banner');
const sideways = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

test('the page starts below one row of 56 px, and nothing scrolls sideways', async ({ page, openAs }) => {
  await openAs('all-modules', `${project}/alerts`);
  for (const size of narrow) {
    await page.setViewportSize(size);
    await expect(rowOf(page)).toBeVisible();
    await expect(page.locator('.sidebar')).toHaveCount(0);
    const top = await page.getByRole('main').evaluate((main) => main.getBoundingClientRect().top);
    expect(top, `at ${size.width} px`).toBeLessThanOrEqual(56);
    await expect.poll(() => sideways(page), `at ${size.width} px`).toBe(0);
    await expect(menuButton(page)).toHaveAccessibleName('Menu: Alerts');
    await expect(rowOf(page).getByRole('button')).toHaveText([/Alerts$/, /^Search/, 'Ever SI']);
  }
  await page.setViewportSize({ width: 801, height: 900 });
  await expect(menuButton(page)).toHaveCount(0);
  await expect(projectMenu(page)).toBeVisible();
});

test('a window whose scale makes it a part of a pixel wider than 800 px has one of the two frames', async ({ baseURL }, testInfo) => {
  // 800 px of the screen's own are 800.45 px of the page here, and only a browser with a window of its own does that.
  const browser = await chromium.launch({ args: ['--force-device-scale-factor=1.333', '--window-size=800,900'] });
  const context = await browser.newContext({ viewport: null, deviceScaleFactor: undefined, baseURL });
  await enterScene(context, 'all-modules', testInfo.testId);
  const page = await context.newPage();
  await page.goto(`${project}/alerts`);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alerts');
  const isBetween = () => !matchMedia('(max-width: 800px)').matches && !matchMedia('(min-width: 801px)').matches;
  expect(await page.evaluate(isBetween)).toBe(true);
  await expect(projectMenu(page).or(menuButton(page))).toBeVisible();
  await browser.close();
});

test('the menu holds the project, the areas in their groups, the menu at the foot and the theme', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('all-modules', `${project}/alerts`);
  await openMenu(page);
  const menu = menuOf(page);
  await expect(menu.getByLabel('Project', { exact: true })).toHaveValue('harbor-cafe');
  await expect(menu.getByRole('link', { name: 'New project' })).toBeVisible();
  await expect(projectMenu(page).getByRole('link')).toHaveText(areas);
  await expect(projectMenu(page).locator('[aria-current="page"]')).toHaveText('Alerts');
  await expect(footButton(page)).toBeInViewport({ ratio: 1 });
  await menu.getByRole('button', { name: 'Switch to the dark theme' }).click();
  expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe('dark');
  await expect(menu).toBeVisible();
});

test('the menu closes on a link, on Escape, on a press outside and with its cross, and the focus comes back', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('all-modules', `${project}/alerts`);
  const menu = menuOf(page);
  const close = [
    () => page.keyboard.press('Escape'),
    () => page.mouse.click(phone.width - 12, 400),
    () => menu.getByRole('button', { name: 'Close the menu' }).click(),
    () => projectMenu(page).getByRole('link', { name: 'Alerts' }).click(),
  ];
  for (const way of close) {
    await openMenu(page);
    await expect.poll(() => menu.evaluate((element) => element.contains(document.activeElement))).toBe(true);
    await way();
    await expect(menu).toBeHidden();
    await expect(menuButton(page)).toBeFocused();
    await expect(page).toHaveURL(`${project}/alerts`);
  }
  await openPage(page, 'runs');
  await expect(menu).toBeHidden();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Run history');
  await expect(menuButton(page)).toHaveAccessibleName('Menu: Research');
});

test('"Back" closes the menu and stays on the page, and the menu leaves no step behind', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('all-modules', `${project}/alerts`);
  const menu = menuOf(page);
  await openMenu(page);
  await page.goBack();
  await expect(menu).toBeHidden();
  await expect(page).toHaveURL(`${project}/alerts`);
  await expect(menuButton(page)).toBeFocused();

  // Closed in another way, or left for another page: one step back is the page before.
  await openPage(page, 'mentions');
  await openMenu(page);
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await openPage(page, 'press');
  await page.goBack();
  await expect(page).toHaveURL(`${project}/mentions`);
  await expect(menu).toBeHidden();
  await page.goBack();
  await expect(page).toHaveURL(`${project}/alerts`);
  await expect(menu).toBeHidden();
});

test('signing out in the menu waits for the step back that closes it', async ({ page, openAs }) => {
  // A step back that comes late, as on a slow phone. One that is still on its way ends the load of the sign-in page.
  await page.addInitScript(() => {
    const back = window.history.back.bind(window.history);
    window.history.back = () => setTimeout(back, 300);
    window.addEventListener('popstate', () => document.documentElement.setAttribute('data-went-back', ''));
  });
  await page.setViewportSize(phone);
  await openAs('key', `${project}/alerts`);
  let wentBack = false;
  await page.route('**/api/session', async (route) => {
    if (route.request().method() === 'DELETE') wentBack = await page.locator('html[data-went-back]').isVisible();
    await route.continue();
  });
  await openMenu(page);
  await footButton(page).click();
  await page.getByRole('button', { name: 'Disconnect' }).click();
  await expect(page.locator('.login-form')).toBeVisible();
  expect(wentBack).toBe(true);
});

test('with the keyboard the focus stays in the menu', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('all-modules', `${project}/alerts`);
  await menuButton(page).focus();
  await page.keyboard.press('Enter');
  const menu = menuOf(page);
  await expect(menu).toBeVisible();
  const controls = await menu.locator('a, button, select').count();
  for (let press = 0; press <= controls; press += 1) {
    await page.keyboard.press('Tab');
    expect(await menu.evaluate((element) => element.contains(document.activeElement)), `after ${press + 1} presses`).toBe(true);
  }
});

test('the menu at the foot opens over the menu, and Escape closes one after the other', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('account', `${project}/alerts`);
  await openMenu(page);
  await footButton(page).click();
  const foot = page.getByRole('dialog', { name: 'Account and workspace' });
  await expect(foot).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(foot).toBeHidden();
  await expect(menuOf(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menuOf(page)).toBeHidden();
});

test('another project, picked in the menu, closes it', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('all-modules', `${project}/alerts`);
  await openMenu(page);
  await menuOf(page).getByLabel('Project', { exact: true }).selectOption('Green Bikes');
  await expect(page).toHaveURL('/projects/green-bikes/overview');
  await expect(menuOf(page)).toBeHidden();
});

test('Ever SI opens from the row and gives the focus back to it', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('key', `${project}/alerts`);
  const launcher = rowOf(page).getByRole('button', { name: 'Ever SI' });
  await launcher.click();
  await expect(page.getByRole('main')).toBeHidden();
  await page.getByRole('complementary', { name: 'Ever SI' }).getByRole('button', { name: 'Close Ever SI' }).click();
  await expect(launcher).toBeFocused();
});

test('a page outside the projects names the workspace', async ({ page, openAs }) => {
  await page.setViewportSize(phone);
  await openAs('account', '/account/team');
  await expect(menuButton(page)).toHaveAccessibleName('Menu: Workspace');
  await openMenu(page);
  await expect(projectMenu(page)).toHaveCount(0);
  await expect(menuOf(page).getByLabel('Project', { exact: true })).toHaveValue('');
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in the row and in the menu in ${colorScheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('all-modules', `${project}/alerts`);
    for (const size of [phone, { width: 700, height: 900 }]) {
      await page.setViewportSize(size);
      await expect(menuButton(page)).toBeVisible();
      await noSeriousFinding(page);
      await openMenu(page);
      await noSeriousFinding(page);
      await page.keyboard.press('Escape');
      await expect(menuOf(page)).toBeHidden();
    }
  });
}
