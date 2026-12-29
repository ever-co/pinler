// SPDX-License-Identifier: Apache-2.0
// What a project repeats and keeps: its schedules, the checks of its watchlist, and following a keyword a run found.
import type { Page } from '@playwright/test';
import { runIds } from '../stand-in/research.ts';
import { watchIds } from '../stand-in/research-plans.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { countOf, loseFirstAnswer } from './lost-answer.ts';

const project = '/projects/harbor-cafe';
const phone = { width: 375, height: 812 };
/** Where the pictures of the screens go when a person asks for them. */
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;

/** Every text reaches its contrast in the light theme and in the dark one; the pictures show both. */
async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png`, fullPage: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

const fits = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
const watch = (page: Page, id: string) => page.locator(`#watch-${id}`);

/** Gives the supplier of keywords its keys, so it can measure ranks. */
async function setUpRanks(page: Page) {
  const answer = await page.request.patch('/api/v1/providers/made-up-keywords/settings', {
    data: { credentials: { login: 'made-up', password: 'made-up' } },
  });
  expect(answer.ok()).toBe(true);
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test.describe('the schedules', () => {
  test('say what repeats, how often and when next, and pause and resume', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/schedules`);
    const rows = page.getByRole('table', { name: 'Recurring checks' }).locator('tbody tr');
    await expect(rows).toHaveCount(2);
    for (const heading of ['Operation', 'Interval', 'Next check', 'State']) {
      await expect(page.getByRole('columnheader', { name: heading })).toBeVisible();
    }
    await expect(rows.nth(0)).toContainText('Page audit · Made-up audit');
    await expect(rows.nth(0)).toContainText('Every week');
    await expect(rows.nth(0)).toContainText('Active');
    await expect(rows.nth(1)).toContainText('Every 12 hours');
    await expect(rows.nth(1)).toContainText('Paused');
    await inBothThemes(page, 'schedules', testInfo.project.name);

    await rows.nth(1).getByRole('button', { name: 'Resume https://harbor-cafe.example.com/menu' }).click();
    await expect(rows.nth(1)).not.toContainText('Paused');
    await rows.nth(0).getByRole('button', { name: 'Pause https://harbor-cafe.example.com/' }).click();
    await expect(rows.nth(0)).toContainText('Paused');
    await expect(rows.nth(0).getByRole('button', { name: 'Resume https://harbor-cafe.example.com/' })).toHaveText('Resume');
  });

  test('of a project without any lead to the form, also on a phone', async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(phone);
    await openAs('key', '/projects/green-bikes/schedules');
    await expect(page.getByRole('heading', { name: 'No scheduled checks' })).toBeVisible();
    await expect(page.getByText('Choose a research operation and set its frequency.')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Set up a check' })).toHaveAttribute('href', '/projects/green-bikes/research');

    await page.goto(`${project}/schedules`);
    await expect(page.getByRole('button', { name: 'Pause https://harbor-cafe.example.com/' })).toBeVisible();
    expect(await fits(page)).toBe(true);
    await inBothThemes(page, 'schedules-phone', testInfo.project.name);
  });
});

test.describe('the watchlist', () => {
  test('runs a saved check once its price was read', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/watchlist`);
    const menu = watch(page, watchIds.menu);
    await expect(menu.getByRole('heading', { name: 'The menu page' })).toBeVisible();
    await expect(menu).toContainText('https://harbor-cafe.example.com/menu · Page · Page audit · Made-up audit');
    await inBothThemes(page, 'watchlist', testInfo.project.name);
    const before = await countOf(page, 'harbor-cafe', 'runs');
    await menu.getByRole('button', { name: 'Run now' }).click();
    const question = menu.getByRole('form', { name: 'What running The menu page costs' });
    await expect(question).toBeFocused();
    await expect(question.getByText('At most $0.002')).toBeVisible();
    await expect(question.getByText('One run reserves 1 supplier call.')).toBeVisible();
    await inBothThemes(page, 'watchlist-price', testInfo.project.name);
    await question.getByRole('button', { name: 'Cancel' }).click();
    await expect(menu.getByRole('button', { name: 'Run now' })).toBeFocused();
    expect(await countOf(page, 'harbor-cafe', 'runs')).toBe(before);

    await menu.getByRole('button', { name: 'Run now' }).click();
    await question.getByRole('button', { name: 'Start' }).click();
    await expect(page).toHaveURL(new RegExp(`${project}/runs/`));
    await expect(page.getByRole('heading', { name: 'https://harbor-cafe.example.com/menu' })).toBeVisible();
  });

  test('pays once for a check whose answer got lost', async ({ page, openAs }) => {
    await openAs('key', `${project}/watchlist`);
    const before = await countOf(page, 'harbor-cafe', 'runs');
    await loseFirstAnswer(page, `**/watchlist/${watchIds.menu}/runs`);
    const menu = watch(page, watchIds.menu);
    await menu.getByRole('button', { name: 'Run now' }).click();
    await menu.getByRole('button', { name: 'Start' }).click();
    await expect(menu.getByRole('alert')).toBeVisible();
    await menu.getByRole('button', { name: 'Start' }).click();
    await expect(page).toHaveURL(new RegExp(`${project}/runs/`));
    expect(await countOf(page, 'harbor-cafe', 'runs')).toBe(before + 1);
  });

  test('neither starts nor repeats a check before its price is read', async ({ page, openAs }) => {
    let answerPrice = () => undefined as void;
    const held = new Promise<void>((resolve) => (answerPrice = resolve));
    await page.route('**/runs/price', async (route) => {
      await held;
      await route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message: 'The price list does not answer.' } });
    });
    await openAs('key', `${project}/watchlist`);
    const [menu, question] = [watch(page, watchIds.menu), watch(page, watchIds.question)];
    await menu.getByRole('button', { name: 'Run now' }).click();
    await expect(menu.getByText('Reading the price…')).toBeVisible();
    await expect(menu.getByRole('button', { name: 'Start' })).toBeDisabled();
    await question.getByRole('button', { name: 'Set schedule' }).click();
    await expect(question.getByRole('button', { name: 'Create schedule' })).toBeDisabled();
    answerPrice();
    for (const [item, action] of [[menu, 'Start'], [question, 'Create schedule']] as const) {
      await expect(item.getByText('The price could not be read. The provider may still charge for each run.')).toBeVisible();
      await expect(item.getByRole('button', { name: action })).toBeEnabled();
    }
  });

  test('puts a saved check on a schedule', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/watchlist`);
    const menu = watch(page, watchIds.menu);
    await menu.getByRole('button', { name: 'Set schedule' }).click();
    const question = menu.getByRole('form', { name: 'What repeating The menu page costs' });
    await expect(question.getByLabel('Check every')).toHaveValue('1440');
    await question.getByLabel('Check every').selectOption('Hour');
    await expect(question.getByText('Price of one run')).toBeVisible();
    await expect(question.getByText('At most $0.002')).toBeVisible();
    await inBothThemes(page, 'watchlist-schedule', testInfo.project.name);
    await question.getByRole('button', { name: 'Create schedule' }).click();
    await expect(page).toHaveURL(`${project}/schedules`);
    const made = page.getByRole('table', { name: 'Recurring checks' }).locator('tbody tr').nth(0);
    await expect(made).toContainText('https://harbor-cafe.example.com/menu');
    await expect(made).toContainText('Every hour');
  });

  test.describe('of somebody in Berlin', () => {
    test.use({ timezoneId: 'Europe/Berlin' });

    test('repeats every Monday at eight on their clock', async ({ page, openAs }, testInfo) => {
      await openAs('key', `${project}/watchlist`);
      const menu = watch(page, watchIds.menu);
      await menu.getByRole('button', { name: 'Set schedule' }).click();
      const question = menu.getByRole('form', { name: 'What repeating The menu page costs' });
      await question.getByLabel('Check every').selectOption('Hour');
      await expect(question.getByLabel('At', { exact: true })).toHaveCount(0);
      await question.getByLabel('Check every').selectOption('Week');
      const [week, day, hour] = ['Every week', 'Monday', '08:00'];
      await question.getByLabel('At', { exact: true }).fill(hour);
      await expect(question.getByLabel('On', { exact: true })).toHaveValue('monday');
      await expect(question.getByText('Nobody chose a time zone for this project, so it goes by UTC.')).toBeVisible();
      await question.getByRole('button', { name: 'Use Europe/Berlin for this project' }).click();
      await expect(question.getByText('This project goes by the clock of Europe/Berlin.')).toBeVisible();
      await expect(question.getByRole('button', { name: 'Use Europe/Berlin for this project' })).toHaveCount(0);
      await inBothThemes(page, 'watchlist-schedule-hour', testInfo.project.name);
      await question.getByRole('button', { name: 'Create schedule' }).click();
      await expect(page).toHaveURL(`${project}/schedules`);
      const made = page.getByRole('table', { name: 'Recurring checks' }).locator('tbody tr').nth(0);
      await expect(made).toContainText(`${week} on ${day} at ${hour}`);
    });
  });

  test('makes one schedule for a check whose answer got lost', async ({ page, openAs }) => {
    await openAs('key', `${project}/watchlist`);
    const before = await countOf(page, 'harbor-cafe', 'schedules');
    await loseFirstAnswer(page, `**/watchlist/${watchIds.menu}/schedules`);
    const menu = watch(page, watchIds.menu);
    await menu.getByRole('button', { name: 'Set schedule' }).click();
    await menu.getByRole('button', { name: 'Create schedule' }).click();
    await expect(menu.getByRole('alert')).toBeVisible();
    expect(await countOf(page, 'harbor-cafe', 'schedules')).toBe(before + 1);
    await menu.getByRole('button', { name: 'Create schedule' }).click();
    await expect(page).toHaveURL(`${project}/schedules`);
    expect(await countOf(page, 'harbor-cafe', 'schedules')).toBe(before + 1);
  });

  test('leads from a followed keyword to where it was found', async ({ page, openAs }) => {
    await openAs('key', `${project}/watchlist#watch-${watchIds.keyword}`);
    const keyword = watch(page, watchIds.keyword);
    await expect(keyword).toBeFocused();
    await expect(keyword).toContainText('US · en · Location 2840 · mobile');
    await keyword.getByRole('link', { name: 'Source keyword' }).click();
    await expect(page).toHaveURL(`${project}/runs/${runIds.keywords}#finding-4`);
    await expect(page.locator('#finding-4')).toContainText('best flat white');
    await expect(page.locator('#finding-4')).toBeInViewport();
  });

  test('of a project without any says what to save, also on a phone', async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(phone);
    await openAs('key', '/projects/green-bikes/watchlist');
    await expect(page.getByRole('heading', { name: 'No saved research' })).toBeVisible();
    await expect(page.getByText('Save a keyword, buyer question, or page from research setup to repeat its measurement.')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Add item' })).toHaveAttribute('href', '/projects/green-bikes/research');

    await page.goto(`${project}/watchlist`);
    await expect(watch(page, watchIds.menu)).toBeVisible();
    expect(await fits(page)).toBe(true);
    await inBothThemes(page, 'watchlist-phone', testInfo.project.name);
  });
});

test.describe('a keyword of a run', () => {
  test('is followed from its finding and waits on the watchlist', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/runs/${runIds.keywords}`);
    await setUpRanks(page);
    await page.getByRole('button', { name: 'Track keyword vegan breakfast harbor' }).click();
    const finding = page.locator('#finding-5');
    await expect(finding).toBeInViewport();
    const form = finding.getByRole('region', { name: 'Rank watch for vegan breakfast harbor' });
    await expect(form).toContainText('Rank watch · US · en');
    await expect(form.getByRole('button', { name: 'Save rank watch' })).toBeDisabled();
    await form.getByLabel('Rank provider').selectOption('Made-up keywords');
    await form.getByLabel('Rank device').selectOption('mobile');
    await expect(form.getByText('Save this keyword to the Watchlist. You can run or schedule it there.')).toBeVisible();
    await inBothThemes(page, 'rank-watch', testInfo.project.name);
    await form.getByRole('button', { name: 'Save rank watch' }).click();
    await expect(page).toHaveURL(new RegExp(`${project}/watchlist#watch-`));
    const kept = page.getByRole('listitem').filter({ hasText: 'vegan breakfast harbor' });
    await expect(kept).toContainText('Keyword · Rank tracking · Made-up keywords');
    await expect(kept).toBeInViewport();
  });

  test('needs a supplier that measures ranks, and the form closes again', async ({ page, openAs }) => {
    await openAs('key', `${project}/runs/${runIds.keywords}#finding-2`);
    const finding = page.locator('#finding-2');
    await finding.getByRole('button', { name: 'Track keyword' }).click();
    await expect(finding.getByText('No configured rank provider supports this keyword’s location.')).toBeVisible();
    await expect(finding.getByRole('link', { name: 'Manage providers' })).toHaveAttribute('href', `${project}/providers`);
    await finding.getByRole('button', { name: 'Cancel rank watch' }).click();
    await expect(finding.getByText('No configured rank provider supports this keyword’s location.')).toHaveCount(0);
  });
});
