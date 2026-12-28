// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import { expect, test } from './either-app.ts';

const phone = { width: 375, height: 812 };
const tablet = { width: 700, height: 900 };

const navigationOf = (page: Page) => page.getByRole('navigation', { name: 'Project navigation' });

test.describe('on a phone', () => {
  test.use({ viewport: phone });

  test('one select stands for the links and moves between the sections', async ({ page, open }) => {
    await open('/projects/harbor-cafe/alerts');
    const view = page.getByRole('combobox', { name: 'View', exact: true });
    await expect(view).toBeVisible();
    await expect(navigationOf(page).getByRole('link').filter({ visible: true })).toHaveCount(0);
    await expect(view.locator('option')).toHaveCount(17);
    await expect(view).toHaveValue('alerts');
    await view.selectOption('Run history');
    await expect(page).toHaveURL('/projects/harbor-cafe/runs');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Run history');
  });

  test('the address of Ever SI counts as the overview', async ({ page, open }) => {
    await open('/projects/harbor-cafe/si');
    // The open panel covers the rest of the page here.
    await expect(page.getByRole('combobox', { name: 'View', exact: true, includeHidden: true })).toHaveValue('overview');
  });
});

test.describe('on a narrow screen', () => {
  test.use({ viewport: tablet });

  test('the navigation is one row that scrolls on its own', async ({ page, open }) => {
    await open('/projects/harbor-cafe/alerts');
    const links = navigationOf(page).getByRole('link');
    await expect(links).toHaveCount(17);
    const [first, last] = await Promise.all([links.first().boundingBox(), links.last().boundingBox()]);
    expect(last?.y).toBe(first?.y);
    expect(last?.x).toBeGreaterThan(tablet.width);
    await links.last().click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Providers');
  });
});

for (const viewport of [phone, tablet]) {
  test(`nothing scrolls sideways at ${viewport.width} px`, async ({ page, open, workspace }) => {
    await page.setViewportSize(viewport);
    const sideways = () => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    for (const address of ['/', '/providers', '/projects/new', '/projects/gone/overview', '/projects/harbor-cafe/alerts']) {
      await open(address);
      await expect(page.getByRole('heading', { level: 1 }), address).toBeVisible();
      await expect(page.getByText('Loading projects…'), address).toHaveCount(0);
      await expect.poll(sideways, address).toBe(0);
    }
    workspace.listAnswer = { status: 503, body: { message: 'The list rests for a moment.' } };
    await open('/');
    await expect(page.getByRole('main').getByRole('alert')).toBeVisible();
    await expect.poll(sideways).toBe(0);
  });
}
