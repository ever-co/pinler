// SPDX-License-Identifier: Apache-2.0
// The table over a hundred thousand rows that stand on a server: the count first, filters and order in the address, a
// page or all that match, and an action on many as a run that goes on without the page.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const people = '/kit/long-table';
const shown = (page: Page) => page.getByRole('region', { name: 'A hundred thousand rows' });
const count = (page: Page) => shown(page).getByRole('status').first();
const table = (page: Page) => shown(page).getByRole('table', { name: 'People of example.com' });
const names = (page: Page) => table(page).getByRole('rowheader');
const run = (page: Page) => shown(page).getByRole('region', { name: 'Add the tag Trial' });
const isAsWideAsThePage = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);

/** Opens the layer of filters, sets them, and closes it with the keyboard. */
async function filter(page: Page, set: (layer: ReturnType<Page['getByRole']>) => Promise<unknown>) {
  await shown(page).getByRole('button', { name: /^Filter/ }).click();
  await set(page.getByRole('dialog', { name: 'Filter rows' }));
  await page.keyboard.press('Escape');
}

test('the count stands first, with seven columns and one page of the hundred thousand', async ({ page, openAs }) => {
  await openAs('key', people);
  await expect(count(page)).toHaveText('100,000 people, 88,889 may get mail');
  await expect(names(page)).toHaveCount(50);
  await expect(table(page)).toHaveAttribute('aria-rowcount', '100001');
  await expect(table(page).getByRole('columnheader')).toHaveCount(8);
  await expect(shown(page)).toContainText('Rows 1 to 50 of 100,000');
  await shown(page).getByRole('button', { name: /^Columns/ }).click();
  await page.getByRole('dialog', { name: 'Shown columns' }).getByRole('checkbox', { name: 'Language' }).check();
  await expect(table(page).getByRole('columnheader', { name: 'Language' })).toBeVisible();
  await expect(page).toHaveURL(/columns=name%2Cmay%2Ccompany%2Ccountry%2Crole%2Cscore%2Cheard%2Clanguage/);
});

test('filters, order and page stand in the address, so a reload and "back" bring the same rows', async ({ page, openAs }) => {
  await openAs('key', people);
  await filter(page, async (layer) => {
    await layer.getByRole('checkbox', { name: 'Portugal' }).check();
    await layer.getByRole('spinbutton', { name: 'At least' }).fill('50');
    await layer.getByRole('group', { name: 'Company' }).getByRole('searchbox').fill('Halden');
  });
  await expect(page).toHaveURL(/company=Halden/);
  const url = new URL(page.url());
  expect(Object.fromEntries(url.searchParams)).toEqual({ country: 'Portugal', score: '50..', company: 'Halden' });
  await table(page).getByRole('columnheader', { name: 'Score' }).getByRole('button').click();
  await expect(page).toHaveURL(/sort=-score/);
  await expect(table(page).getByRole('row').nth(1)).toContainText('100');
  const found = await count(page).textContent();
  expect(found).not.toContain('100,000');
  await shown(page).getByRole('button', { name: 'Next' }).click();
  await expect(page).toHaveURL(/from=50/);
  await expect(shown(page)).toContainText('Rows 51 to 100 of');
  const second = await names(page).allTextContents();
  await page.reload();
  await expect(count(page)).toHaveText(found ?? '');
  await expect(names(page)).toHaveText(second);
  await page.goBack();
  await expect(shown(page)).toContainText('Rows 1 to 50 of');
  await shown(page).getByRole('button', { name: 'Clear filters' }).click();
  await expect(count(page)).toHaveText('100,000 people, 88,889 may get mail');
});

test('Escape keeps what was typed a moment before, a word or a number', async ({ page, openAs }) => {
  await openAs('key', people);
  await filter(page, (layer) => layer.getByRole('group', { name: 'Company' }).getByRole('searchbox').fill('Halden'));
  await expect(page).toHaveURL(/company=Halden/);
  await filter(page, (layer) => layer.getByRole('spinbutton', { name: 'At least' }).fill('50'));
  await expect(page).toHaveURL(/score=50/);
});

test('a typed name works and stands in no address, so a reload forgets it and keeps the other filters', async ({ page, openAs }) => {
  const asked: string[] = [];
  page.on('request', (request) => asked.push(request.url()));
  await openAs('key', `${people}?country=Portugal`);
  await expect(names(page)).toHaveCount(50);
  const portugal = (await count(page).textContent()) ?? '';
  await filter(page, (layer) => layer.getByRole('group', { name: 'Name' }).getByRole('searchbox').fill('Duarte'));
  await expect(count(page)).not.toHaveText(portugal);
  await expect(names(page).filter({ hasNotText: 'Duarte' })).toHaveCount(0);
  await table(page).getByRole('columnheader', { name: 'Score' }).getByRole('button').click();
  await expect(page).toHaveURL(/sort=-score/);
  expect(Object.fromEntries(new URL(page.url()).searchParams)).toEqual({ country: 'Portugal', sort: '-score' });
  await expect(names(page).filter({ hasNotText: 'Duarte' })).toHaveCount(0);
  expect(asked.filter((address) => address.includes('Duarte'))).toEqual([]);
  await page.reload();
  await expect(count(page)).toHaveText(portugal);
  // Whoever writes a name into the address by hand gets the list without it.
  await page.goto(`${people}?country=Portugal&name=Duarte`);
  await expect(count(page)).toHaveText(portugal);
});

test('a text is asked once, when the typing pauses', async ({ page, openAs }) => {
  const asked: string[] = [];
  page.on('request', (request) => {
    if (!request.url().endsWith('/stand-in/people')) return;
    const { filters } = request.postDataJSON() as { filters: { text: string }[] };
    asked.push(...filters.map(({ text }) => text));
  });
  await openAs('key', people);
  await expect(names(page)).toHaveCount(50);
  await filter(page, async (layer) => {
    // Six letters in one moment: how fast the machine of the test types would decide otherwise.
    await layer.getByRole('group', { name: 'Name' }).getByRole('searchbox').evaluate((field: HTMLInputElement) => {
      for (const letter of 'Ines D') {
        field.value += letter;
        field.dispatchEvent(new InputEvent('input', { bubbles: true }));
      }
    });
    await expect(count(page)).not.toContainText('100,000');
  });
  expect(asked).toEqual(['Ines D']);
});

test('the box above selects the page, a second press all that match, and other filters let go of them', async ({ page, openAs }) => {
  await openAs('key', `${people}?country=Portugal`);
  await table(page).getByRole('checkbox', { name: 'Select this page' }).check();
  await expect(shown(page).getByRole('region', { name: '50 rows selected' })).toBeVisible();
  const total = /^([\d,]+) people/.exec((await count(page).textContent()) ?? '')?.[1];
  await shown(page).getByRole('button', { name: `Select all ${total} that match` }).click();
  await expect(shown(page).getByRole('region', { name: `All ${total} that match are selected` })).toBeVisible();
  await shown(page).getByRole('button', { name: 'Next' }).click();
  await expect(shown(page)).toContainText('Rows 51 to 100 of');
  await expect(table(page).getByRole('checkbox', { name: 'Select this page' })).toBeChecked();
  await filter(page, (layer) => layer.getByRole('checkbox', { name: 'Spain' }).check());
  await expect(shown(page).getByRole('region', { name: /selected/ })).toHaveCount(0);
});

test('on a phone the page and all that match are chosen above the cards', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('key', `${people}?country=Portugal`);
  await expect(names(page)).toHaveCount(50);
  await shown(page).getByRole('checkbox', { name: 'Select this page' }).check();
  await shown(page).getByRole('button', { name: /^Select all [\d,]+ that match$/ }).click();
  await expect(shown(page).getByRole('region', { name: /^All [\d,]+ that match are selected$/ })).toBeVisible();
});

test('an action on all that match names its number, runs without the page, and tells what failed', async ({ page, openAs }) => {
  await openAs('key', people);
  await table(page).getByRole('checkbox', { name: 'Select this page' }).check();
  await shown(page).getByRole('button', { name: 'Select all 100,000 that match' }).click();
  await shown(page).getByRole('button', { name: 'Add the tag Trial' }).click();
  await expect(run(page)).toContainText('90,000 people get the tag Trial.');
  await expect(run(page)).toContainText('10,000 left out: they have the tag already');
  await expect(run(page)).toBeFocused();
  await noSeriousFinding(page);
  await run(page).getByRole('button', { name: 'Add the tag to 90,000 people' }).click();
  await expect(run(page)).toContainText(/of 90,000 done/);
  await page.reload();
  await expect(run(page)).toBeVisible();
  await expect(run(page)).not.toBeFocused();
  await expect(run(page)).toContainText('89,993 done · 10,000 left out · 7 failed', { timeout: 20_000 });
  await expect(run(page).getByRole('listitem')).toHaveCount(5);
  await run(page).getByRole('button', { name: 'Show all 7' }).click();
  await expect(run(page).getByRole('listitem')).toHaveCount(7);
  await run(page).getByRole('button', { name: 'Undo' }).click();
  await expect(run(page)).toContainText('89,990 given back · 3 were changed by hand and stay');
  await run(page).getByRole('button', { name: 'Close' }).click();
  await expect(run(page)).toHaveCount(0);
});

test('a run can be stopped, and calling it off before it begins keeps what was chosen', async ({ page, openAs }) => {
  await openAs('key', `${people}?country=Japan`);
  await names(page).first().waitFor();
  await table(page).getByRole('checkbox', { name: /^Select / }).nth(1).check();
  await shown(page).getByRole('button', { name: 'Add the tag Trial' }).click();
  await run(page).getByRole('button', { name: 'Cancel' }).click();
  await expect(shown(page).getByRole('region', { name: '1 row selected' })).toBeVisible();
  await table(page).getByRole('checkbox', { name: 'Select this page' }).check();
  await shown(page).getByRole('button', { name: /^Select all/ }).click();
  await shown(page).getByRole('button', { name: 'Add the tag Trial' }).click();
  // The server says nothing more about how far it is, so the action still runs when "Stop" is pressed.
  await page.route(/step=read/, () => undefined);
  await run(page).getByRole('button', { name: /^Add the tag to/ }).click();
  await run(page).getByRole('button', { name: 'Stop' }).click();
  await expect(run(page)).toContainText('Stopped');
  await run(page).getByRole('button', { name: 'Close' }).click();
  await expect(shown(page).getByRole('region', { name: /selected/ })).toHaveCount(0);
});

test('an estimate says so wherever its number stands, and a refusal has a sign of its own', async ({ page, openAs }) => {
  await openAs('key', people);
  const estimate = page.getByRole('region', { name: 'A count that is an estimate' });
  await expect(estimate.getByRole('status')).toHaveText('About 41,200 rows');
  await expect(estimate).toContainText('Rows 1 to 3 of about 41,200');
  await estimate.getByRole('checkbox', { name: 'Select this page' }).check();
  await estimate.getByRole('button', { name: 'Select all that match, about 41,200' }).click();
  await expect(estimate.getByRole('region', { name: 'All that match are selected, about 41,200' })).toBeVisible();
  const refused = estimate.getByRole('row').filter({ hasText: 'Do not write' });
  await expect(refused.getByRole('cell', { name: 'Do not write' }).locator('svg')).toBeVisible();
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in ${colorScheme}, and nothing wider than the page at any width`, async ({ page, openAs }) => {
    await openAs('key', people);
    await expect(names(page)).toHaveCount(50);
    await page.emulateMedia({ colorScheme });
    for (const width of [1440, 1000, 700, 375, 320]) {
      await page.setViewportSize({ width, height: 900 });
      await expect.poll(() => isAsWideAsThePage(page), `at ${width} px`).toBe(true);
      if (width === 1440 || width === 375) await noSeriousFinding(page);
    }
  });
}
