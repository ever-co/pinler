// SPDX-License-Identifier: Apache-2.0
import { readFile } from 'node:fs/promises';
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { expectOpenPage } from './menu.ts';

const toolbox = '/projects/harbor-cafe/toolbox';
const shots = process.env.PINLER_TOOLBOX_SHOTS;

/** Keeps a picture of the page when a folder for them is named, for the pull request. */
async function keep(page: Page, name: string) {
  if (!shots) return;
  await page.screenshot({ path: `${shots}/${test.info().project.name}-${name}.png`, fullPage: true });
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test('the toolbox finds jobs, tools and recipes by words, area and key, each with its price', async ({ page, openAs }) => {
  await openAs('toolbox', toolbox);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Toolbox');
  await expectOpenPage(page, 'toolbox');
  await expect(page.getByRole('tab', { name: 'Jobs (3)' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Find the email of a person' })).toBeVisible();
  await keep(page, 'find');
  await noSeriousFinding(page);

  await page.getByRole('tab', { name: 'Tools (3)' }).click();
  const email = page.getByRole('listitem').filter({ has: page.getByRole('link', { name: 'Email of a person' }) });
  await expect(email).toContainText('$0.01 a call');
  await expect(email).toContainText('Own key');
  await expect(email).toContainText('About persons');
  const links = page.getByRole('listitem').filter({ has: page.getByRole('link', { name: 'Links of a page' }) });
  await expect(links).toContainText('Free');
  await expect(links).toContainText('No key needed');

  await page.getByRole('searchbox', { name: 'Words' }).fill('email');
  await page.getByRole('search', { name: 'Search the toolbox' }).getByRole('button', { name: 'Search' }).click();
  await expect(page).toHaveURL(/q=email/);
  await expect(page.getByRole('tab', { name: 'Tools (1)' })).toBeVisible();
  await page.getByRole('checkbox', { name: 'Without a key only' }).check();
  await expect(page).toHaveURL(/keyless=yes/);
  await expect(page.getByRole('tab', { name: 'Tools (0)' })).toBeVisible();
  await page.getByRole('tab', { name: 'Tools (0)' }).click();
  await expect(page.getByText('No tool fits this search.')).toBeVisible();
});

test('a tool runs from a form made from its input, priced first, and its result reads as a table with its receipt', async ({ page, openAs }) => {
  await openAs('toolbox', `${toolbox}/tools/pages_links`);
  await expect(page.getByRole('heading', { name: 'Links of a page' })).toBeVisible();
  await expect(page.getByText('Free', { exact: true })).toBeVisible();
  const address = page.getByRole('textbox', { name: 'Page address' });
  await expect(address).toHaveAttribute('type', 'url');
  await expect(page.getByRole('spinbutton', { name: /^Limit/ })).toHaveValue('20');
  await keep(page, 'tool');
  await noSeriousFinding(page);

  await address.fill('not a page');
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  await expect(page.getByText('must be a web address')).toBeVisible();

  await address.fill('https://harbor-cafe.example.com/');
  await page.getByRole('button', { name: 'Price it' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'At most' })).toContainText(/^At most \$0\.00/);
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  const run = page.getByRole('region', { name: 'Run of pages.links' });
  await expect(run.getByText('Found', { exact: true })).toBeVisible();
  await expect(run.getByText('No key', { exact: true })).toBeVisible();
  const result = run.getByRole('table', { name: 'Result' });
  await expect(result.locator('tbody tr')).toHaveCount(3);
  await expect(result).toContainText('https://harbor-cafe.example.com/menu');
  await keep(page, 'tool-run');
  await noSeriousFinding(page);

  await run.getByRole('link', { name: 'Open the run' }).click();
  await expect(page).toHaveURL(`${toolbox}/runs/run-4`);
  const downloading = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download CSV' }).click();
  const file = await downloading;
  expect(file.suggestedFilename()).toBe('run-run-4.csv');
  const lines = ['"url","text"', '"https://harbor-cafe.example.com/menu","menu"', '"https://harbor-cafe.example.com/opening-hours","opening hours"'];
  lines.push('"https://harbor-cafe.example.com/contact","contact"');
  expect(await readFile(await file.path(), 'utf8')).toBe(`\uFEFF${lines.join('\r\n')}\r\n`);
});

test('a tool about persons says what it needs: its own key, then people search', async ({ page, openAs }) => {
  await openAs('toolbox', `${toolbox}/tools/contacts_email`);
  await expect(page.getByText('Give Full name or First name and Last name.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Connect Contact Lookup' })).toBeVisible();
  // The schema gives this field no title: its label is made from the name `fullName`.
  await page.getByRole('textbox', { name: /^Full name$/ }).fill('Ada Lane');
  await page.getByRole('textbox', { name: 'Domain of the company' }).fill('harbor-cafe.example.com');
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  await expect(page.getByRole('alert')).toHaveText('Connect your own key for Contact Lookup first.');
});

test('a job lists the tools that do it, and a recipe plans its price before it runs', async ({ page, openAs }) => {
  await openAs('toolbox', `${toolbox}/jobs/page_links_list`);
  await expect(page.getByRole('heading', { name: 'List the links of a page' })).toBeVisible();
  await expect(page.getByText('1 tool does it')).toBeVisible();
  await page.getByRole('textbox', { name: 'Page address' }).fill('https://harbor-cafe.example.com/');
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  await expect(page.getByRole('region', { name: 'Run of pages.links' }).getByRole('table', { name: 'Result' })).toBeVisible();
  await noSeriousFinding(page);

  await page.goto(`${toolbox}/recipes/lead-list`);
  await expect(page.getByRole('list', { name: 'Steps' }).getByRole('listitem')).toHaveCount(2);
  await page.getByRole('textbox', { name: 'Domains' }).fill('harbor-cafe.example.com\ngreen-bikes.example.com');
  await page.getByRole('checkbox', { name: 'A first run over a few items only' }).check();
  await page.getByRole('button', { name: 'Plan it' }).click();
  const plan = page.getByRole('table', { name: 'Plan' });
  await expect(plan.locator('tbody tr')).toHaveCount(2);
  await expect(page.getByRole('status').filter({ hasText: 'At most' })).toContainText(/^At most \$0\.09/);
  await expect(page.getByText('A step that must run has no tool.')).toBeVisible();
  await keep(page, 'recipe');
  await noSeriousFinding(page);
});

test('the runs show whose key each used and what it cost, and a run shows why it failed', async ({ page, openAs }) => {
  await openAs('toolbox', `${toolbox}/runs`);
  const runs = page.getByRole('table', { name: 'Runs of tools' });
  await expect(runs.locator('tbody tr')).toHaveCount(3);
  await expect(runs.getByRole('row', { name: /pages\.links/ })).toContainText('No key');
  await expect(runs.getByRole('row', { name: /Failed/ })).toContainText('Own key');
  await keep(page, 'runs');
  await noSeriousFinding(page);

  await runs.getByRole('row', { name: /Failed/ }).getByRole('link').click();
  await expect(page).toHaveURL(`${toolbox}/runs/run-refused`);
  await expect(page.getByText('The service refused the key.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Download CSV' })).toHaveCount(0);
  await noSeriousFinding(page);
});

test('on a phone each run is a card that shows its cost and when it started', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('toolbox', `${toolbox}/runs`);
  const cells = page.getByRole('table', { name: 'Runs of tools' }).locator('tbody td');
  await expect(cells.last()).toBeVisible();
  const right = await cells.evaluateAll((found) => Math.max(...found.map((cell) => cell.getBoundingClientRect().right)));
  expect(right).toBeLessThan(375);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(375);
});

// A test holds at most two accessibility scans, the slowest steps in WebKit, so it stays well inside its time.
test('the connections list each service with whether it can run', async ({ page, openAs }) => {
  await openAs('toolbox', `${toolbox}/connections`);
  await expect(page.getByRole('listitem').filter({ hasText: 'Contact Lookup' })).toContainText('Not connected');
  await expect(page.getByRole('listitem').filter({ hasText: 'Own CRM' })).toContainText('Can run');
  await noSeriousFinding(page);
});

test('a connection keeps its key without showing it, and says when its catalog names no call to check it', async ({ page, openAs }) => {
  await openAs('toolbox', `${toolbox}/connections`);
  await page.getByRole('link', { name: 'Own CRM' }).click();
  const token = page.getByLabel(/^Token/);
  await expect(token).toHaveAttribute('type', 'password');
  await expect(token).toHaveValue('');
  await expect(page.getByText('Kept. Enter a new key to replace it.')).toBeVisible();
  await expect(page.getByRole('textbox', { name: /^Server/ })).toHaveValue('https://crm.harbor-cafe.test');
  await page.getByRole('button', { name: 'Check', exact: true }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Not checked' })).toContainText('The catalog names no call to check Own CRM with');
  await keep(page, 'connection');
  await noSeriousFinding(page);
});

test('a saved key is never shown, the connection checks itself once, and goes away when removed', async ({ page, openAs }) => {
  await openAs('toolbox', `${toolbox}/connections/contacts`);
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('is a key this service needs: fill it in')).toBeVisible();
  await page.getByLabel(/^API key/).fill('key-made-up-for-the-test');
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('Connection saved.')).toBeVisible();
  await expect(page.getByLabel(/^API key/)).toHaveValue('');
  await expect(page.getByText('Kept. Enter a new key to replace it.')).toBeVisible();
  await expect(page.getByText('key-made-up-for-the-test')).toHaveCount(0);
  await page.getByRole('button', { name: 'Check', exact: true }).click();
  const answer = page.getByRole('status').filter({ hasText: 'Works' });
  await expect(answer).toContainText('Contact Lookup answered with this connection.');
  await expect(answer).toContainText(/\$0\.02/);

  await page.getByRole('button', { name: 'Remove the connection' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Remove the connection' }).click();
  await expect(page.getByText('Connection removed.')).toBeVisible();
  await expect(page.getByText('Not kept')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Check', exact: true })).toHaveCount(0);
});

test('an owner sets the budget and turns people search on with its purpose', async ({ page, openAs }) => {
  await openAs('toolbox', `${toolbox}/settings`);
  await expect(page.getByText('Spent this month')).toBeVisible();
  await expect(page.getByText(/^\$0\.37$/)).toBeVisible();
  await expect(page.getByRole('spinbutton', { name: /^Most in a day/ })).toHaveValue('5');
  await page.getByRole('spinbutton', { name: /^Most in a day/ }).fill('8');
  await page.getByRole('button', { name: 'Save the budget' }).click();
  await expect(page.getByText('Budget saved.')).toBeVisible();
  await expect(page.getByText(/^of \$8\.00$/)).toBeVisible();

  const people = page.getByRole('switch', { name: 'People search' });
  await expect(people).not.toBeChecked();
  await people.click();
  await page.getByRole('textbox', { name: /^Purpose/ }).fill('Short');
  await page.getByRole('button', { name: 'Turn it on' }).click();
  await expect(page.getByText('must say in 10 to 500 characters what people search is for')).toBeVisible();
  await page.getByRole('textbox', { name: /^Purpose/ }).fill('Reach the owners of cafes that asked for a tasting.');
  await page.getByRole('button', { name: 'Turn it on' }).click();
  await expect(people).toBeChecked();
  await expect(page.getByText('For: Reach the owners of cafes that asked for a tasting.')).toBeVisible();
  await expect(page.getByText('Turned on', { exact: true })).toBeVisible();
  await keep(page, 'settings');
  await noSeriousFinding(page);
});

test('a member only reads the budget, people search and the connections', async ({ page, openAs }) => {
  await openAs('toolbox-member', `${toolbox}/settings`);
  await expect(page.getByText('Only owners of the workspace set the budget.')).toBeVisible();
  await expect(page.getByText(/^of \$5\.00$/)).toBeVisible();
  await expect(page.getByText('Off', { exact: true })).toBeVisible();
  await expect(page.getByRole('main').locator('input, [role="switch"]')).toHaveCount(0);
  await page.goto(`${toolbox}/connections/crm`);
  await expect(page.getByText('Only owners of the workspace connect services.')).toBeVisible();
  await expect(page.getByRole('main').locator('form')).toHaveCount(0);
  await expect(page.getByRole('definition').filter({ hasText: /^Kept$/ })).toHaveCount(1);
  await expect(page.getByRole('button', { name: 'Check', exact: true })).toBeVisible();
});

// The row as it was while the feature drew it: its names, where they lead, and the tab each page below them marks.
const tabs = [
  ['Find', toolbox],
  ['Runs', `${toolbox}/runs`],
  ['Connections', `${toolbox}/connections`],
  ['Budget and people search', `${toolbox}/settings`],
] as const;
const below = [
  ['Find', `${toolbox}/tools/contacts_email`],
  ['Find', `${toolbox}/jobs/page_links_list`],
  ['Find', `${toolbox}/recipes/lead-list`],
  ['Runs', `${toolbox}/runs/run-links`],
  ['Connections', `${toolbox}/connections/contacts`],
] as const;

test('one row leads to the four pages and marks the tab of every page below them', async ({ page, openAs }) => {
  await openAs('toolbox', toolbox);
  const row = page.getByRole('main').getByRole('navigation').filter({ hasText: 'Budget and people search' });
  const links = row.getByRole('link');
  for (const [name, address] of tabs) {
    await row.getByRole('link', { name, exact: true }).click();
    await expect(page).toHaveURL(address);
    await expect(row.locator('[aria-current="page"]')).toHaveText([name]);
    await expect(links).toHaveText(tabs.map(([label]) => label));
    for (const [place, [, href]] of tabs.entries()) await expect(links.nth(place)).toHaveAttribute('href', href);
  }
  for (const [name, address] of below) {
    await page.goto(address);
    await expect(row.locator('[aria-current="page"]')).toHaveText([name]);
  }
});

test('on a phone the parts of the toolbox and a result stay readable', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openAs('toolbox', `${toolbox}/runs/run-links`);
  await expect(page.getByRole('navigation', { name: 'Toolbox, pages' })).toBeVisible();
  await expect(page.getByRole('table', { name: 'Result' })).toBeVisible();
  await keep(page, 'phone-run');
  await noSeriousFinding(page);
});
