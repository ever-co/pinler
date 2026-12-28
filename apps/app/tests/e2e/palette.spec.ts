// SPDX-License-Identifier: Apache-2.0
// The command palette: one field over the places and actions of the frame, opened by Ctrl+K or the search button.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { projectPages } from './menu.ts';

const address = '/projects/harbor-cafe/overview';
const palette = (page: Page) => page.getByRole('dialog', { name: 'Search pages and actions' });
const field = (page: Page) => palette(page).getByRole('combobox', { name: 'Search pages and actions' });
const opener = (page: Page) => page.getByRole('banner').getByRole('button', { name: 'Search' });

/** The key does nothing before the frame is drawn, so it waits for the button beside it. */
async function searchByKey(page: Page) {
  await expect(opener(page)).toBeVisible();
  await page.keyboard.press('Control+k');
  await expect(field(page)).toBeFocused();
}

test('Ctrl+K opens the search, a word finds a section, and Enter opens it', async ({ page, openAs }) => {
  await openAs('key', address);
  await searchByKey(page);
  await field(page).fill('aler');
  await expect(palette(page).getByRole('option').first()).toHaveText(/^Alerts/);
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/projects/harbor-cafe/alerts');
  await expect(palette(page)).toBeHidden();
});

test('the entries come in groups, and the arrows choose a project to open', async ({ page, openAs }) => {
  await openAs('key', address);
  await opener(page).click();
  await expect(palette(page).getByRole('group', { name: 'This project' }).getByRole('option').first()).toHaveText('Home');
  const projects = palette(page).getByRole('group', { name: 'Projects' }).getByRole('option');
  await expect(projects.filter({ hasText: 'Green Bikes' })).toHaveCount(1);
  await expect(palette(page).getByRole('group', { name: 'Create' }).getByRole('option')).toHaveText([
    'New research',
    'New project',
  ]);
  await field(page).fill('green');
  const options = palette(page).getByRole('option');
  await expect(options).toHaveText(['Green Bikes']);
  await page.keyboard.press('ArrowDown');
  await expect(options.first()).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/projects/green-bikes/overview');
});

test('a search without an answer says so, and Escape gives the focus back', async ({ page, openAs }) => {
  await openAs('key', address);
  await opener(page).focus();
  await page.keyboard.press('Enter');
  await field(page).fill('qqqq');
  await expect(palette(page).getByRole('option')).toHaveCount(0);
  await expect(palette(page).getByRole('status')).toContainText('qqqq');
  await page.keyboard.press('Escape');
  await expect(palette(page)).toBeHidden();
  await expect(opener(page)).toBeFocused();
});

const oldNames = [
  ['Overview', 'Home'],
  ['Visibility', 'AI answers'],
  ['Providers', 'Connections'],
  ['Agency reports', 'Agency reportsReports'],
  ['Run history', 'Run historyResearch'],
  ['Audit history', 'Site health'],
] as const;

test('the names pages had before find them first', async ({ page, openAs }) => {
  await openAs('all-modules', address);
  await searchByKey(page);
  for (const [old, name] of oldNames) {
    await field(page).fill(old);
    await expect(palette(page).getByRole('option').first(), old).toHaveText(name);
  }
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/projects/harbor-cafe/audit-history');
  await expect(palette(page)).toBeHidden();
});

test('there are more pages than the old menu had, and each stands there once', async ({ page, openAs }) => {
  await openAs('all-modules', address);
  await opener(page).click();
  const options = palette(page).getByRole('group', { name: 'This project' }).getByRole('option');
  const names = await options.allTextContents();
  expect(new Set(names).size).toBe(names.length);
  for (const [, name] of oldNames) expect(names).toContain(name);
  expect(names.length).toBeGreaterThan(projectPages.length);
});

test('a page that is off says so, and opens the page that says what to do', async ({ page, openAs }) => {
  await openAs('left-out', address);
  await searchByKey(page);
  await field(page).fill('alerts');
  await expect(palette(page).getByRole('option')).toHaveText(['AlertsOff for the workspace']);
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/projects/harbor-cafe/alerts');
  await expect(page.locator('[data-state="off_workspace"]')).toBeVisible();
  // What the operator left out of the installation is not there at all.
  await searchByKey(page);
  await field(page).fill('toolbox');
  await expect(palette(page).getByRole('option')).toHaveCount(0);
});

test('a page for owners says so to everybody else', async ({ page, openAs }) => {
  await openAs('invited', address);
  await searchByKey(page);
  await field(page).fill('settings');
  const places = palette(page).getByRole('group', { name: 'Workspace' }).getByRole('option');
  const forOwners = places.filter({ hasText: 'Only for owners' });
  await expect(forOwners).toHaveCount(1);
  await forOwners.click();
  await expect(page).toHaveURL('/settings/workspace');
  await expect(page.locator('[data-state="not_your_role"]')).toBeVisible();
});

for (const scheme of ['light', 'dark'] as const) {
  test(`the open search has no serious accessibility finding in ${scheme}`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await openAs('left-out', address);
    for (const size of [{ width: 1440, height: 900 }, { width: 375, height: 812 }]) {
      await page.setViewportSize(size);
      await searchByKey(page);
      await expect(palette(page).getByRole('option').filter({ hasText: 'Off for the workspace' }).first()).toBeVisible();
      await noSeriousFinding(page);
      await page.keyboard.press('Escape');
    }
  });
}

test('on a phone the magnifier opens the search, and it fits the screen', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('key', address);
  await opener(page).click();
  await expect(field(page)).toBeFocused();
  const box = await palette(page).boundingBox();
  expect(box?.width).toBeLessThanOrEqual(375);
  const sideways = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
  expect(sideways).toBe(false);
});
