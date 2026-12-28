// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import type { Scene } from '../stand-in/state.ts';
import { expect, test } from './browser.ts';

const request = 'Which links does the home page have?';

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

/**
 * Opens a page with no project, where no Ever SI stands, as the start page is. A request kept while Ever SI of its
 * project is open is taken there at once.
 */
async function openOutsideProjects(page: Page, openAs: (scene: Scene, address?: string) => Promise<void>, scene: Scene) {
  await openAs(scene, '/kit');
  await expect(page.getByRole('heading', { name: 'Kit' })).toBeVisible();
}

test('the request typed on the start page is asked in Ever SI of its project, once', async ({ page, openAs }) => {
  await openOutsideProjects(page, openAs, 'chat');
  await page.evaluate((text) => sessionStorage.setItem('pinler.start.request', JSON.stringify({ text, projectId: 'harbor-cafe' })), request);
  await page.goto('/projects/harbor-cafe/si');
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await expect(chat.getByText(request)).toBeVisible();
  await expect(chat.getByRole('list', { name: 'What Ever SI did' }).getByRole('listitem').nth(1)).toContainText('Waits for your yes');
  expect(await page.evaluate(() => sessionStorage.getItem('pinler.start.request'))).toBeNull();

  await page.reload();
  await expect(chat.getByRole('heading', { name: 'What should Pinler do?' })).toBeVisible();
  await expect(chat.getByText(request)).toHaveCount(0);
});

test('without a model of the workspace, Pinler says where to start and asks nobody', async ({ page, openAs }) => {
  await openOutsideProjects(page, openAs, 'chat-no-model');
  await page.evaluate((text) => sessionStorage.setItem('pinler.start.request', JSON.stringify({ text, projectId: 'harbor-cafe' })), request);
  await page.goto('/projects/harbor-cafe/si');
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await expect(chat.getByRole('status').filter({ hasText: 'No workspace model configured.' })).toBeVisible();
  await expect(chat.getByText(request)).toBeVisible();
  await expect(chat.getByText('Here is where to start.')).toBeVisible();
  await expect(chat.getByRole('button', { name: 'Estimate run' })).toBeDisabled();
  await expect(chat.getByRole('button', { name: 'Ask Ever SI' })).toBeDisabled();
  await expect(chat.getByRole('list', { name: 'What Ever SI did' })).toHaveCount(0);
  expect(await page.evaluate(() => sessionStorage.getItem('pinler.start.request'))).toBeNull();
});

test('a visitor hears that a check with a provider needs an account', async ({ page, openAs }) => {
  await openOutsideProjects(page, openAs, 'visitor-no-model');
  await page.evaluate((text) => sessionStorage.setItem('pinler.start.request', JSON.stringify({ text, projectId: 'harbor-cafe' })), request);
  await page.goto('/projects/harbor-cafe/si');
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await expect(chat.getByText('Provider checks and schedules need an account. Everything you do here moves into it when you sign up.')).toBeVisible();
});

test('a request made for another project waits for that one', async ({ page, openAs }) => {
  await openOutsideProjects(page, openAs, 'chat');
  const kept = JSON.stringify({ text: request, projectId: 'green-bikes' });
  await page.evaluate((value) => sessionStorage.setItem('pinler.start.request', value), kept);
  await page.goto('/projects/harbor-cafe/si');
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await expect(chat.getByRole('heading', { name: 'What should Pinler do?' })).toBeVisible();
  await expect(chat.getByText(request)).toHaveCount(0);
  expect(await page.evaluate(() => sessionStorage.getItem('pinler.start.request'))).toBe(kept);
});

test('a question can be about the page beside Ever SI', async ({ page, openAs }) => {
  await openAs('chat', '/projects/harbor-cafe/alerts');
  await page.getByRole('navigation', { name: 'Project navigation' }).getByRole('button', { name: 'Ever SI', exact: true }).click();
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await chat.getByRole('button', { name: 'Ask about this page' }).click();
  await expect(chat.getByText('Asked on Alerts')).toBeVisible();
  await chat.getByRole('button', { name: 'Ask without this page' }).click();
  await expect(chat.getByText('Asked on Alerts')).toHaveCount(0);

  await chat.getByRole('button', { name: 'Ask about this page' }).click();
  await chat.getByRole('textbox', { name: 'Research question' }).fill('Which of these needs me first?');
  await page.keyboard.press('Enter');
  const asked = chat.getByRole('listitem').filter({ hasText: 'Which of these needs me first?' });
  await expect(asked).toContainText('Asked on Alerts');
  await expect(chat.getByRole('button', { name: 'Ask about this page' })).toBeVisible();
});
