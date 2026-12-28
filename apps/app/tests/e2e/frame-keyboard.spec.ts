// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import { expect, test } from './either-app.ts';
import { footButton, isOldApp, projectMenu } from './menu.ts';

const focused = (page: Page) =>
  page.evaluate(() => {
    const element = document.activeElement;
    return element?.id || element?.textContent?.trim() || element?.getAttribute('href') || '';
  });

test('"Skip to content" comes first and leads past the navigation', async ({ page, open }) => {
  await open('/projects/harbor-cafe/alerts');
  await expect(page.getByLabel('Project', { exact: true })).toHaveValue('harbor-cafe');
  await page.keyboard.press('Tab');
  const skip = page.getByRole('link', { name: 'Skip to content' });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/projects/harbor-cafe/alerts#content');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('main').locator(':focus')).toHaveCount(1);
});

test('the keyboard reaches every control of the sidebar in the order of the eye', async ({ page, open }) => {
  await open('/projects/harbor-cafe/alerts');
  await expect(page.getByLabel('Project', { exact: true })).toHaveValue('harbor-cafe');
  const reached: string[] = [];
  const last = isOldApp ? 'Disconnect' : ((await footButton(page).textContent()) ?? '');
  await page.keyboard.press('Tab');
  for (let step = 0; step < 30 && !reached.includes(last); step += 1) {
    await page.keyboard.press('Tab');
    reached.push(await focused(page));
  }
  const entries = await projectMenu(page).getByRole('link').allTextContents();
  expect(reached.slice(1, 6)).toEqual(['project', 'New project', 'Ever SI', ...entries.slice(0, 2)]);
  expect(reached).toEqual(expect.arrayContaining(entries));
  expect(reached).toContain(last);
});
