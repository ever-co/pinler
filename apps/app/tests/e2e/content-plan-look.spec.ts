// SPDX-License-Identifier: Apache-2.0
// How the section "Content" reads: its contrast in both themes, and its width on a phone and beside Ever SI. With
// PINLER_CONTENT_SCREENSHOTS set to a folder, each situation is also kept as a picture.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const content = '/projects/harbor-cafe/content';
const pictures = process.env.PINLER_CONTENT_SCREENSHOTS;

async function readsWell(page: Page, theme: 'light' | 'dark', name: string, engine: string) {
  await page.emulateMedia({ colorScheme: theme });
  await noSeriousFinding(page);
  if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png`, fullPage: true });
}

async function inBothThemes(page: Page, name: string, engine: string) {
  await readsWell(page, 'light', name, engine);
  await readsWell(page, 'dark', name, engine);
}

const fitsTheScreen = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);

/** Every part of the section that a person opens, open at once. */
async function openEverything(page: Page) {
  await page.getByRole('button', { name: 'Edit settings' }).click();
  const topics = Array.from({ length: 51 }, (_topic, at) => `topic ${at + 1}`).join(', ');
  await page.getByLabel('Topics to cover').fill(topics);
  await page.getByRole('button', { name: 'Save settings' }).click();
  await expect(page.getByText('Keep 50 entries at most: remove 1.')).toBeVisible();
  const queue = page.getByRole('region', { name: 'Writing queue' });
  await queue.getByText('Add your own headlines').click();
  await queue.getByLabel('One headline per line').fill('Acme Booking for beginners\n???');
  await queue.getByRole('button', { name: 'Add to the queue' }).click();
  await expect(queue.getByText('Skipped "???". Give the headline some words.')).toBeVisible();
  await queue.getByRole('button', { name: 'Edit' }).last().click();
}

test.beforeEach(async ({ page }) => {
  // Each test reads the whole page twice for its contrast, which takes long on a busy machine.
  test.slow();
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

const sizes = { wide: { width: 1440, height: 900 }, phone: { width: 375, height: 812 } };

for (const width of ['wide', 'phone'] as const) {
  test(`a section without anything yet reads in both themes and fits the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('key', content);
    await expect(page.getByText('No suggestion waiting')).toBeVisible();
    await expect(page.getByText('The queue is empty')).toBeVisible();
    await expect(page.getByText('No article yet')).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `empty-${width}`, testInfo.project.name);
  });

  test(`a section in use reads in both themes and fits the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('content', content);
    await expect(page.getByText(/Being written/)).toBeVisible();
    await expect(page.getByText(/rival\.example ranks 3/)).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `in-use-${width}`, testInfo.project.name);
  });

  test(`a section with every form open reads in both themes and fits the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('content', content);
    await openEverything(page);
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `open-${width}`, testInfo.project.name);
  });
}

test('beside the open Ever SI the section still fits its place', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize({ width: 1200, height: 900 });
  await openAs('content', content);
  await page.getByRole('button', { name: 'Ever SI' }).first().click();
  await expect(page.getByRole('complementary', { name: 'Ever SI' })).toBeVisible();
  await expect(page.getByText(/Being written/)).toBeVisible();
  expect(await fitsTheScreen(page)).toBe(true);
  await inBothThemes(page, 'beside-si', testInfo.project.name);
});

const plan = /\/api\/v1\/projects\/harbor-cafe\/content\//;

test('while the plan is read, each panel says so with grey rows', async ({ page, openAs }, testInfo) => {
  let letGo = () => {};
  const held = new Promise<void>((done) => {
    letGo = done;
  });
  await page.route(plan, async (route) => {
    await held;
    await route.continue();
  });
  await openAs('content', content);
  for (const words of ['Loading content settings…', 'Loading suggestions…', 'Loading the writing queue…', 'Loading articles…']) {
    await expect(page.getByText(words)).toBeVisible();
  }
  await inBothThemes(page, 'loading-wide', testInfo.project.name);
  letGo();
  await expect(page.getByText(/Being written/)).toBeVisible();
  await expect(page.getByText('Loading the writing queue…')).toHaveCount(0);
});

test('a plan that cannot be read says why in each panel', async ({ page, openAs }, testInfo) => {
  const message = 'The database did not answer. Try again in a minute.';
  await page.route(plan, (route) => route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message } }));
  await openAs('content', content);
  await expect(page.getByRole('alert')).toHaveText([message, message, message, message]);
  await expect(page.getByText('The queue is empty')).toHaveCount(0);
  await expect(page.getByText('No suggestion waiting')).toHaveCount(0);
  await expect(page.getByText('No article yet')).toHaveCount(0);
  await inBothThemes(page, 'failed-wide', testInfo.project.name);
});
