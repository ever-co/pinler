// SPDX-License-Identifier: Apache-2.0
// The work of a research project without a mouse: every step is reached with Tab, shows where the focus stands, and
// leaves the focus where the work goes on.
import type { Locator, Page } from '@playwright/test';
import { runIds } from '../stand-in/research.ts';
import { watchIds } from '../stand-in/research-plans.ts';
import { expect, test } from './browser.ts';

const project = '/projects/harbor-cafe';
/** More stops than any of these pages has between two steps. */
const mostStops = 120;

/** The focus is drawn on the element itself, or on the label around it when a choice is drawn as a card. */
const isMarked = (element: Element) =>
  [element, element.closest('label')].some((part) => {
    if (!part) return false;
    const { outlineStyle, outlineWidth, boxShadow } = getComputedStyle(part);
    return (outlineStyle !== 'none' && outlineWidth !== '0px') || boxShadow !== 'none';
  });

/** Goes on with Tab from where the focus stands until this control has it. */
async function tabTo(page: Page, control: Locator) {
  await expect(control).toBeVisible();
  await expect(control).toBeEnabled();
  for (let stop = 0; stop < mostStops; stop += 1) {
    await page.keyboard.press('Tab');
    if (await control.evaluate((element) => element === document.activeElement)) {
      expect(await control.evaluate(isMarked)).toBe(true);
      await expect(control).toBeInViewport();
      return;
    }
  }
  throw new Error(`Tab does not reach ${control.toString()}`);
}

async function press(page: Page, control: Locator) {
  await tabTo(page, control);
  await page.keyboard.press('Enter');
}

/** Picks a choice of a list by typing how it begins. */
async function pick(page: Page, list: Locator, choice: string) {
  await tabTo(page, list);
  await page.keyboard.type(choice);
  await expect(list.locator('option:checked')).toHaveText(choice);
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test('a run is priced and started, and a mark of its advice leads into the findings', async ({ page, openAs }) => {
  await openAs('key', `${project}/research`);
  await tabTo(page, page.getByRole('radio', { name: /^Made-up audit/ }));
  await tabTo(page, page.getByLabel('Page address'));
  await page.keyboard.type('https://harbor-cafe.example.com/menu');
  await expect(page.getByText('At most $0.002')).toBeVisible();
  await press(page, page.getByRole('button', { name: 'Run research' }));
  await expect(page).toHaveURL(new RegExp(`${project}/runs/`));

  await openAs('key', `${project}/runs/${runIds.audit}`);
  await press(page, page.getByRole('region', { name: 'Recommendations' }).getByRole('link', { name: 'Evidence 4' }));
  await expect(page).toHaveURL(`${project}/runs/${runIds.audit}#finding-4`);
  const finding = page.locator('#finding-4');
  await press(page, finding.getByText('Observation details'));
  await expect(finding).toContainText('/img/room.jpg');
});

test('a task is decided, and the focus is back at its button', async ({ page, openAs }) => {
  await openAs('key', `${project}/actions`);
  const title = 'Say more in the title';
  const item = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: title }) });
  const update = page.getByRole('button', { name: `Update action: ${title}` });
  await press(page, update);
  await pick(page, item.getByLabel('Priority'), 'High');
  await tabTo(page, item.getByLabel('Owner'));
  await page.keyboard.type('Mia');
  await press(page, item.getByRole('button', { name: 'Save action' }));
  await expect(item).toContainText('Owner · Mia');
  await expect(item).toContainText('High priority');
  await expect(update).toBeFocused();
});

test('a task that leaves the shown ones hands the focus to the list', async ({ page, openAs }) => {
  await openAs('key', `${project}/actions`);
  const plan = page.getByRole('region', { name: 'Recommended actions' });
  await pick(page, plan.getByLabel('Status'), 'Dismissed');
  const item = plan.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Describe the six images' }) });
  await press(page, page.getByRole('button', { name: 'Update action: Describe the six images' }));
  await pick(page, item.getByLabel('Status'), 'Open');
  await press(page, item.getByRole('button', { name: 'Save action' }));
  await expect(page.getByRole('heading', { name: 'No actions with this status' })).toBeVisible();
  await expect(plan.getByRole('heading', { name: 'Recommended actions' })).toBeFocused();
});

test('a saved check is repeated, and its schedule paused and resumed', async ({ page, openAs }) => {
  await openAs('key', `${project}/watchlist`);
  const menu = page.locator(`#watch-${watchIds.menu}`);
  await press(page, menu.getByRole('button', { name: 'Set schedule' }));
  const question = menu.getByRole('form', { name: 'What repeating The menu page costs' });
  await expect(question).toBeFocused();
  await press(page, question.getByRole('button', { name: 'Cancel' }));
  await expect(menu.getByRole('button', { name: 'Set schedule' })).toBeFocused();
  await page.keyboard.press('Enter');
  await pick(page, question.getByLabel('Check every'), 'Hour');
  await press(page, question.getByRole('button', { name: 'Create schedule' }));
  await expect(page).toHaveURL(`${project}/schedules`);

  const made = page.getByRole('table', { name: 'Recurring checks' }).locator('tbody tr').nth(0);
  await expect(made).toContainText('Every hour');
  for (const [turn, state] of [['Pause', 'Paused'], ['Resume', 'Active']] as const) {
    if (turn === 'Pause') await tabTo(page, made.getByRole('button', { name: turn }));
    await page.keyboard.press('Enter');
    await expect(made).toContainText(state);
    await expect(made.getByRole('button', { name: turn === 'Pause' ? 'Resume' : 'Pause' })).toBeFocused();
  }
});
