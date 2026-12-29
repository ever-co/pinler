// SPDX-License-Identifier: Apache-2.0
// What only this app does, or what only its stand-in can show. The `frame-*` files hold the rest for both apps.
import type { Route } from '@playwright/test';
import { expect, test } from './browser.ts';
import { whileStandingIn } from './stand-ins.ts';
import { expectOpenPage, openFootMenu, openPage } from './menu.ts';

test('the page is named after the product, and the source comes as a download', async ({ page, openAs }) => {
  await openAs('key');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
  const menu = await openFootMenu(page);
  await expect(menu.getByRole('link', { name: 'Download source code' })).toHaveAttribute('download', '');
  await expect(page).toHaveTitle('Ever Pinler');
  await expect(page.locator('meta[name="description"]')).toHaveAttribute(
    'content',
    'See how people find you in search and AI answers. Find places to list your product and track the results.',
  );
});

test('a section is built anew for another project or run, and only then', async ({ page, openAs }) => {
  await openAs('key');
  const note = page.getByLabel('Note');
  await note.fill('kept');
  await page.locator('.crumb').getByRole('link', { name: 'Harbor Cafe' }).click();
  await expect(page).toHaveURL('/projects/harbor-cafe/overview');
  await expect(note).toHaveValue('kept');
  await page.getByLabel('Project', { exact: true }).selectOption('Green Bikes');
  await expect(page).toHaveURL('/projects/green-bikes/overview');
  await expect(page.getByText('A card of Green Bikes')).toBeVisible();
  await expect(note).toHaveValue('');
  await expect(page.getByLabel('Project', { exact: true })).toHaveValue('green-bikes');
  await page.goBack();
  await expect(page.getByLabel('Project', { exact: true })).toHaveValue('harbor-cafe');
});

test('a section of the providers page gets the first project', async ({ page, openAs }) => {
  await openAs('key', '/providers');
  await expect(page.getByTestId('provider-project')).toHaveText('Harbor Cafe');
});

test.describe('New project', () => {
  test('an empty workspace explains who the site should reach on a phone', async ({ page, openAs }) => {
    await page.setViewportSize({ width: 360, height: 760 });
    await openAs('empty');
    await expect(page.getByText('Add a site to see how it appears in search and AI answers.')).toBeVisible();
    await expect(page.getByLabel('Market', { exact: true })).toHaveAccessibleDescription('Country code, such as US or DE');
    await expect(page.getByLabel('Language', { exact: true })).toHaveAccessibleDescription('Language code, such as en or de');
    const create = page.getByRole('button', { name: 'Create project' });
    await create.scrollIntoViewIfNeeded();
    await expect(create).toBeInViewport();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
  });

  test('a refusal of the server says why and keeps what was typed', async ({ page, openAs }) => {
    await openAs('empty');
    await page.getByLabel('Project name').fill('Corner Bakery');
    await page.getByLabel('Site domain').fill('corner-bakery');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page.getByRole('alert')).toHaveText('Enter the domain of a site.');
    await expect(page.getByLabel('Project name')).toHaveValue('Corner Bakery');
  });

  test('the new project stands first in the picker before the list is read again', async ({ page, openAs }) => {
    await openAs('key', '/projects/new');
    await expect(page.getByRole('link', { name: 'New project' })).toHaveAttribute('aria-current', 'page');
    const options = page.getByLabel('Project', { exact: true }).locator('option');
    await expect(options).toHaveText(['Select project', 'Harbor Cafe', 'Green Bikes']);
    const heldReads: Route[] = [];
    let isHolding = true;
    await page.route(/\/api\/v1\/projects\?/, async (route) => {
      if (isHolding) heldReads.push(route);
      else await route.fallback();
    });
    await page.getByLabel('Project name').fill('Corner Bakery');
    await page.getByLabel('Site domain').fill('corner-bakery.example.com');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect.poll(() => heldReads.length).toBeGreaterThan(0);
    await expect(options).toHaveText(['Select project', 'Corner Bakery', 'Harbor Cafe', 'Green Bikes']);
    isHolding = false;
    await Promise.all(heldReads.map((route) => route.fallback()));
  });

  test('a request from the start page goes along to Ever SI', async ({ page, openAs }) => {
    await openAs('empty', '/kit');
    await expect(page.getByRole('heading', { name: 'Kit' })).toBeVisible();
    const text = 'Study corner-bakery.example.com for me';
    await page.evaluate((request) => sessionStorage.setItem('pinler.start.request', JSON.stringify({ text: request })), text);
    await page.goto('/');
    await expect(page.getByLabel('Project name')).toHaveValue('corner-bakery.example.com');
    await page.getByRole('button', { name: 'Create project' }).click();
    // Ever SI of the new project asks the request, and takes it, so a reload does not ask it again.
    await expect(page.getByRole('complementary', { name: 'Ever SI' }).getByText(text)).toBeVisible();
    expect(await page.evaluate(() => sessionStorage.getItem('pinler.start.request'))).toBeNull();
  });
});

test.describe('the side panel', () => {
  test('opens at the left, moves, survives another section and returns the focus', async ({ page, openAs }) => {
    await openAs('key');
    const launcher = page.getByRole('button', { name: 'Ever SI', exact: true });
    const panel = page.getByRole('complementary', { name: 'Ever SI' });
    await launcher.click();
    await expect(panel).toBeVisible();
    await expect(page.locator('.app-shell')).toHaveClass('app-shell chat-left');
    await panel.getByRole('button', { name: 'Place on right' }).click();
    await expect(page.locator('.app-shell')).toHaveClass('app-shell chat-right');
    await openPage(page, 'alerts');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alerts');
    await expect(page.locator('.app-shell')).toHaveClass('app-shell chat-right');
    await panel.getByRole('button', { name: 'Expand panel' }).click();
    await expect(page.getByRole('main')).toBeHidden();
    await panel.getByRole('button', { name: 'Close Ever SI' }).click();
    await expect(panel).toBeHidden();
    await expect(launcher).toBeFocused();
  });

  test('has an address, and closing it there leaves no way back into it', async ({ page, openAs }) => {
    await openAs('key', '/projects/harbor-cafe/alerts');
    await page.evaluate(() => history.pushState(null, '', '/projects/harbor-cafe/si'));
    await page.reload();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
    await expectOpenPage(page, 'overview');
    const panel = page.getByRole('complementary', { name: 'Ever SI' });
    await panel.getByRole('button', { name: 'Close Ever SI' }).click();
    await expect(page).toHaveURL('/projects/harbor-cafe/overview');
    await page.goBack();
    await expect(page).toHaveURL('/projects/harbor-cafe/alerts');
    await expect(panel).toBeHidden();
  });

  test('a link inside it closes it and leaves the focus alone', async ({ page, openAs }) => {
    await openAs('key');
    const launcher = page.getByRole('button', { name: 'Ever SI', exact: true });
    await launcher.click();
    await expect(page.getByRole('complementary', { name: 'Ever SI' })).toBeVisible();
    await whileStandingIn('fixture-panel', async () => {
      await page.getByRole('link', { name: 'Open alerts' }).click();
      await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alerts');
      await expect(page.getByRole('complementary', { name: 'Ever SI' })).toBeHidden();
      await expect(launcher).not.toBeFocused();
    });
  });

  test('is closed where no project is open', async ({ page, openAs }) => {
    await openAs('key');
    await page.getByRole('button', { name: 'Ever SI' }).click();
    await page.getByRole('link', { name: 'New project' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Create project');
    await expect(page.locator('.app-shell')).toHaveClass('app-shell chat-closed');
  });
});

test('a card that fails says so, and the rest of the page goes on', async ({ page, openAs }) => {
  await openAs('key');
  const failure = page.getByRole('alert');
  await expect(failure).toContainText('This part of the page could not be shown.');
  await expect(page.getByText('A card of Harbor Cafe')).toBeVisible();
  await failure.getByRole('button', { name: 'Try again' }).click();
  await expect(page.getByText('Drawn at the second try')).toBeVisible();
});

test('a feature is gone everywhere while its module is off', async ({ page, openAs }) => {
  await openAs('key');
  await expect(page.getByText('Here while its module is on')).toBeVisible();
  await openAs('switched-off');
  await expect(page.getByText('A card of Harbor Cafe')).toBeVisible();
  await expect(page.getByText('Here while its module is on')).toHaveCount(0);
  await page.goto('/fixture/switched');
  await expect(page.locator('[data-state="off_workspace"]')).toContainText('This page is switched off');
});

test('an address that opens nothing names it, and leads into the workspace', async ({ page, openAs }) => {
  await openAs('nobody', '/nothing');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Page not found');
  await openAs('key', '/projects/harbor-cafe/alerts/1');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Page not found');
  await page.getByRole('link', { name: 'Open your workspace' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
});

test('the new page is announced by its heading', async ({ page, openAs }) => {
  await openAs('key');
  // Parts of a page may speak too, such as the proof of a site on the overview. The one that announces pages is read whole.
  const announcer = page.locator('p[aria-live="polite"][aria-atomic="true"]');
  await expect(announcer).toHaveText('');
  await openPage(page, 'briefs');
  await expect(announcer).toHaveText('Briefs');
});
