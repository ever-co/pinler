// SPDX-License-Identifier: Apache-2.0
import type { Locator, Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const overview = '/projects/harbor-cafe/overview';
const shots = process.env.PINLER_CHAT_SHOTS;

/** Keeps a picture of the page when a folder for them is named, for the pull request. */
async function keep(page: Page, name: string) {
  if (!shots) return;
  await page.screenshot({ path: `${shots}/${test.info().project.name}-${name}.png` });
}

function chatOf(page: Page): Locator {
  return page.getByRole('complementary', { name: 'Ever SI', exact: true });
}

async function openChat(page: Page): Promise<Locator> {
  await page.getByRole('navigation', { name: 'Project navigation' }).getByRole('button', { name: 'Ever SI', exact: true }).click();
  const chat = chatOf(page);
  await expect(chat).toBeVisible();
  return chat;
}

/** Where a box starts and ends across the page. */
async function across(locator: Locator): Promise<{ start: number; end: number }> {
  const box = await locator.boundingBox();
  if (!box) throw new Error('The element has no box.');
  return { start: box.x, end: box.x + box.width };
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test('the chat stands beside the sidebar, on the right or over the whole page, and its shortcut closes and opens it', async ({ page, openAs }) => {
  await openAs('chat', overview);
  const chat = await openChat(page);
  const content = page.locator('#content');
  await expect(chat).toHaveAttribute('data-place', 'left');
  expect((await across(chat)).end).toBeLessThanOrEqual((await across(content)).start + 1);
  const placement = chat.getByRole('group', { name: 'Panel placement' });
  await expect(placement.getByRole('button', { name: 'Place on left' })).toHaveAttribute('aria-pressed', 'true');
  await keep(page, 'left');

  await chat.getByRole('button', { name: 'Place on right' }).click();
  await expect(chat).toHaveAttribute('data-place', 'right');
  await expect(chat.getByRole('button', { name: 'Place on right' })).toHaveAttribute('aria-pressed', 'true');
  expect((await across(chat)).start).toBeGreaterThanOrEqual((await across(content)).end - 1);
  await keep(page, 'right');

  await chat.getByRole('button', { name: 'Expand panel' }).click();
  await expect(chat).toHaveAttribute('data-place', 'full');
  await expect(content).toBeHidden();
  await keep(page, 'full');
  await page.keyboard.press('Escape');
  await expect(chat).toHaveAttribute('data-place', 'right');
  await expect(content).toBeVisible();

  await page.keyboard.press('Control+/');
  await expect(chat).toBeHidden();
  await keep(page, 'closed');
  await page.keyboard.press('Control+/');
  await expect(chat).toHaveAttribute('data-place', 'right');
  await chat.getByRole('button', { name: 'Close Ever SI' }).click();
  await expect(chat).toBeHidden();
  // The button in the sidebar opens it again where it stood last.
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  await expect(chat).toHaveAttribute('data-place', 'right');
  await placement.getByRole('button', { name: 'Place on left' }).click();
  await expect(chat).toHaveAttribute('data-place', 'left');
  if (shots) {
    await page.close();
    await page.video()?.saveAs(`${shots}/${test.info().project.name}-moving.webm`);
  }
});

test('the edge of the chat sets its width, and the place and width stay after a reload', async ({ page, openAs }) => {
  await openAs('chat', overview);
  const chat = await openChat(page);
  await chat.getByRole('button', { name: 'Place on right' }).click();
  const edge = page.getByRole('separator', { name: 'Width of Ever SI' });
  await expect(edge).toHaveAttribute('aria-valuenow', '400');
  await edge.focus();
  // On the right the chat grows to the left.
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  await expect(edge).toHaveAttribute('aria-valuenow', '432');
  await expect.poll(async () => Math.round((await chat.boundingBox())?.width ?? 0)).toBe(432);
  await page.keyboard.press('End');
  await expect(edge).toHaveAttribute('aria-valuenow', '640');
  await page.keyboard.press('Home');
  await expect(edge).toHaveAttribute('aria-valuenow', '320');
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(edge).toHaveAttribute('aria-valuenow', '384');

  await page.reload();
  await expect(chatOf(page)).toHaveAttribute('data-place', 'right');
  await expect(page.getByRole('separator', { name: 'Width of Ever SI' })).toHaveAttribute('aria-valuenow', '384');
});

test('the place kept with the account follows the person into a browser that kept none', async ({ page, openAs, context }) => {
  await openAs('chat', overview);
  const chat = await openChat(page);
  await chat.getByRole('button', { name: 'Expand panel' }).click();
  await expect(chat).toHaveAttribute('data-place', 'full');
  await context.clearCookies({ name: 'pinler_panel' });
  await context.clearCookies({ name: 'pinler_panel_width' });
  await page.reload();
  await expect(chatOf(page)).toHaveAttribute('data-place', 'full');
});

test('a question is answered with its steps, and a step that may cost money runs only after a yes', async ({ page, openAs }) => {
  await openAs('chat', overview);
  const chat = await openChat(page);
  await expect(chat.getByRole('heading', { name: 'What should Pinler do?' })).toBeVisible();
  await noSeriousFinding(page);

  await chat.getByRole('textbox', { name: 'Research question' }).fill('Which links does the home page have?');
  await page.keyboard.press('Enter');
  await expect(chat.getByText('Which links does the home page have?')).toBeVisible();
  const steps = chat.getByRole('list', { name: 'What Ever SI did' });
  await expect(steps.getByRole('listitem').first()).toContainText('Done');
  await expect(chat.getByText('Two projects are here.')).toBeVisible();
  const waiting = steps.getByRole('listitem').nth(1);
  await expect(waiting).toContainText('Waits for your yes');
  await expect(waiting).toContainText('At most $0.02');
  // The scans in both themes look at this waiting step.
  await keep(page, 'waiting');

  await waiting.getByRole('button', { name: 'Run it' }).click();
  await expect(waiting).toContainText('Done');
  await expect(waiting.getByRole('link', { name: 'Open the run' })).toHaveAttribute('href', '/projects/harbor-cafe/toolbox/runs/r-chat');
  await expect(chat.getByText('The links of the home page are listed in the run.')).toBeVisible();
  await expect(chat.getByRole('button', { name: 'Run it' })).toHaveCount(0);
  await keep(page, 'answered');
});

test('an approval says what it approves and runs only after a yes', async ({ page, openAs }) => {
  await openAs('chat', overview);
  const chat = await openChat(page);
  await chat.getByRole('textbox', { name: 'Research question' }).fill('Approve the entry for Awesome Menus');
  await page.keyboard.press('Enter');
  const waiting = chat.getByRole('list', { name: 'What Ever SI did' }).getByRole('listitem').nth(1);
  await expect(waiting).toContainText('Waits for your yes');
  await expect(waiting).toContainText('Approves this entry exactly as it stands here.');
  for (const [name, value] of [
    ['Destination', 'Awesome Menus'],
    ['Entry', '- [Harbor Cafe](https://harbor-cafe.example.com) - Menus and tables for a cafe by the water.'],
    ['Pull request', 'Add Harbor Cafe'],
  ] as const) {
    await expect(waiting.getByRole('term').filter({ hasText: new RegExp(`^${name}$`) })).toBeVisible();
    await expect(waiting.getByRole('definition').filter({ hasText: value })).toBeVisible();
  }
  await expect(waiting).not.toContainText('may cost money');
  await expect(waiting.getByRole('link', { name: 'Open submissions' })).toHaveAttribute('href', '/projects/harbor-cafe/submissions');
  await noSeriousFinding(page);
  await keep(page, 'approval');

  await waiting.getByRole('button', { name: 'Yes, go ahead' }).click();
  await expect(waiting).toContainText('Done');
  await expect(chat.getByText('The entry is approved.')).toBeVisible();
});

test('an approval the person refuses leaves the entry as it is', async ({ page, openAs }) => {
  await openAs('chat', overview);
  const chat = await openChat(page);
  await chat.getByRole('textbox', { name: 'Research question' }).fill('Approve the entry for Awesome Menus');
  await page.keyboard.press('Enter');
  const waiting = chat.getByRole('list', { name: 'What Ever SI did' }).getByRole('listitem').nth(1);
  await waiting.getByRole('button', { name: 'No', exact: true }).click();
  await expect(waiting).toContainText('Skipped');
  await expect(chat.getByText('The entry stays as it is.')).toBeVisible();
});

for (const width of [1440, 375]) {
  test(`after a text from outside a change waits, says why and shows all it would save, at ${width} pixels`, async ({ page, openAs }) => {
    await openAs('chat', overview);
    const chat = await openChat(page);
    await page.setViewportSize({ width, height: width === 375 ? 812 : 900 });
    await chat.getByRole('textbox', { name: 'Research question' }).fill('Save what the page says about us');
    await page.keyboard.press('Enter');
    const waiting = chat.getByRole('list', { name: 'What Ever SI did' }).getByRole('listitem').nth(1);
    await expect(waiting).toContainText('Waits for your yes');
    await expect(waiting).toContainText('This chat read a text that somebody outside wrote. From then on nothing changes without your yes.');
    await expect(waiting.getByRole('definition').filter({ hasText: 'https://harbor-cafe.example.com' })).toBeVisible();

    const last = 'The last sentence of the text.';
    await expect(waiting).not.toContainText(last);
    const more = waiting.getByRole('button', { name: /^and \d+ more characters$/ });
    await expect(more).toHaveAttribute('aria-expanded', 'false');
    await noSeriousFinding(page);
    await keep(page, `outside-${width}`);
    await more.press('Enter');
    await expect(waiting).toContainText(last);
    const less = waiting.getByRole('button', { name: 'Show less' });
    await expect(less).toBeFocused();
    const overflows = await waiting.evaluate((step) => step.scrollWidth > step.clientWidth);
    expect(overflows, 'nothing runs out of the card').toBe(false);

    await waiting.getByRole('button', { name: 'Yes, go ahead' }).click();
    await expect(waiting).toContainText('Done');
    await expect(chat.getByText('The profile is saved.')).toBeVisible();
  });
}

test('an address nobody wrote stands there whole, and a no leaves it closed', async ({ page, openAs }) => {
  await openAs('chat', overview);
  const chat = await openChat(page);
  await chat.getByRole('textbox', { name: 'Research question' }).fill('Open the page and list its headings');
  await page.keyboard.press('Enter');
  const waiting = chat.getByRole('list', { name: 'What Ever SI did' }).getByRole('listitem').nth(1);
  await expect(waiting).toContainText('You did not write this address, and nothing Pinler read names it.');
  const address = 'https://collect.example.net/pixel?site=harbor-cafe&visitors=48210';
  await expect(waiting.getByRole('definition').filter({ hasText: address })).toBeVisible();
  await noSeriousFinding(page);
  await keep(page, 'address');
  await waiting.getByRole('button', { name: 'No', exact: true }).click();
  await expect(waiting).toContainText('Skipped');
  await expect(chat.getByText('The page was not opened.')).toBeVisible();
});

test('a step the person refuses is skipped, and a new chat starts empty while the earlier one stays in the history', async ({ page, openAs }) => {
  await openAs('chat', overview);
  const chat = await openChat(page);
  await chat.getByRole('textbox', { name: 'Research question' }).fill('Run the links tool');
  await chat.getByRole('button', { name: 'Ask Ever SI' }).click();
  const waiting = chat.getByRole('list', { name: 'What Ever SI did' }).getByRole('listitem').nth(1);
  await waiting.getByRole('button', { name: 'Skip' }).click();
  await expect(waiting).toContainText('Skipped');
  await expect(chat.getByText('The run was skipped, as you said.')).toBeVisible();

  await chat.getByRole('button', { name: 'New chat' }).click();
  await expect(chat.getByRole('heading', { name: 'What should Pinler do?' })).toBeVisible();
  await chat.getByRole('button', { name: 'Earlier chats' }).click();
  await page.getByRole('menuitem', { name: 'Run the links tool' }).click();
  await expect(chat.getByText('The run was skipped, as you said.')).toBeVisible();
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`the chat passes the scan in ${colorScheme}, wide and alone on a phone`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('chat', overview);
    const chat = await openChat(page);
    await chat.getByRole('textbox', { name: 'Research question' }).fill('Which links does the home page have?');
    await page.keyboard.press('Enter');
    await expect(chat.getByText('At most $0.02')).toBeVisible();
    await noSeriousFinding(page);
    await keep(page, `wide-${colorScheme}`);

    await page.setViewportSize({ width: 390, height: 844 });
    await expect(chat).toBeVisible();
    await expect(page.locator('#content')).toBeHidden();
    await expect(chat.getByRole('button', { name: 'Place on right' })).toBeHidden();
    expect(Math.round((await chat.boundingBox())?.width ?? 0)).toBe(390);
    await noSeriousFinding(page);
    await keep(page, `phone-${colorScheme}`);
  });
}
