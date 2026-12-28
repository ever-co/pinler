// SPDX-License-Identifier: Apache-2.0
// Settings, Modules and plugins: what an owner switches, sets and connects.
import type { Locator, Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { menuEntry, openFootMenu } from './menu.ts';

const address = '/settings/modules';
const phone = { width: 375, height: 812 };
const rowOf = (page: Page, title: string) => page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: title }) });
const switchOf = (page: Page, title: string) => page.getByRole('switch', { name: title });

async function openSetUp(page: Page, title: string) {
  await page.getByText(`Set up ${title}`).click();
  return rowOf(page, title);
}

test('the menu of a project follows the switches', async ({ page, openAs }) => {
  await openAs('key', address);
  await switchOf(page, 'Alerts').click();
  await page.getByRole('link', { name: 'Ever Pinler' }).click();
  await expect(menuEntry(page, 'research')).toBeVisible();
  await expect(menuEntry(page, 'alerts')).toHaveCount(0);
  await page.goto('/projects/harbor-cafe/alerts');
  await expect(page.locator('[data-state="off_workspace"]')).toContainText('This page is switched off');
});

test('the modules stand in the groups of the menu, each one once', async ({ page, openAs }) => {
  await openAs('all-modules', address);
  const modules = page.getByRole('region', { name: 'Modules', exact: true });
  await expect(modules.getByRole('list')).toHaveCount(5);
  const titlesIn = (list: Locator) => list.getByRole('heading').evaluateAll((all) => all.map(({ textContent }) => textContent?.trim()));
  expect(await titlesIn(modules.getByRole('list').first())).toEqual(['Overview', 'Alerts', 'Reports']);
  const groups = {
    Research: ['Research', 'Visibility in answers', 'Site data', 'Site audit'],
    Reach: ['Content', 'Mentions', 'Submissions'],
    'Tools and set-up': ['Connections', 'Toolbox', 'Modules and plugins'],
    'Behind every page': ['Chat', 'Projects', 'Run history', 'Usage', 'Press Preview', 'Words'],
  };
  for (const [name, titles] of Object.entries(groups)) expect(await titlesIn(modules.getByRole('list', { name, exact: true }))).toEqual(titles);
  const all = await titlesIn(modules);
  expect(new Set(all).size).toBe(all.length);
});

test('what cannot be switched off says why, and changes with the reason', async ({ page, openAs }) => {
  await openAs('key', address);
  await expect(switchOf(page, 'Modules and plugins')).toBeDisabled();
  await expect(switchOf(page, 'Modules and plugins')).toHaveAccessibleDescription('Modules and plugins is always on.');
  await expect(rowOf(page, 'Made-up data')).toContainText('was chosen by the operator for everybody here.');
  const runs = switchOf(page, 'Run history');
  await expect(runs).toBeDisabled();
  await expect(runs).toHaveAccessibleDescription('Run history stays on, because Alerts needs it.');
  await switchOf(page, 'Alerts').click();
  await expect(runs).toBeEnabled();
  await runs.click();
  await expect(runs).not.toBeChecked();
});

test('a refused change goes back and says why', async ({ page, openAs }) => {
  await openAs('changes-fail', address);
  const content = switchOf(page, 'Content');
  await content.click();
  await expect(rowOf(page, 'Content').getByRole('alert')).toContainText('no key to seal them with');
  await expect(content).toBeChecked();
});

test('a refusal because of another window brings the list up to date', async ({ page, openAs }) => {
  await openAs('key', address);
  await switchOf(page, 'Alerts').click();
  const runs = switchOf(page, 'Run history');
  await expect(runs).toBeEnabled();
  await page.request.put('/stand-in/modules', { data: { on: 'alerts' } });
  await runs.click();
  await expect(switchOf(page, 'Alerts')).toBeChecked();
  await expect(runs).toBeDisabled();
  await expect(rowOf(page, 'Run history').getByRole('alert')).toContainText('because Alerts needs it.');
});

test('a secret is saved, and never shown again', async ({ page, openAs }) => {
  const secret = 'made-up-token-4711';
  const answers: Promise<string>[] = [];
  page.on('response', (response) => {
    if (response.url().includes('/api/')) answers.push(response.text());
  });
  await openAs('key', address);
  await expect(rowOf(page, 'Example Search')).toContainText('Needs setup');
  const row = await openSetUp(page, 'Example Search');
  const token = row.getByLabel('Access token');
  await expect(token).toHaveAttribute('type', 'password');
  await token.fill('   ');
  await row.getByRole('button', { name: 'Save account' }).click();
  await expect(token).toHaveAccessibleDescription('It must be filled in.');
  await expect(token).toBeFocused();
  await token.fill(secret);
  await row.getByRole('button', { name: 'Save account' }).click();
  await expect(row.getByText('Account saved.')).toBeVisible();
  await expect(token).toHaveValue('');
  await expect(token).toHaveAccessibleDescription('Saved. Enter a new value to replace it.');
  await expect(row.getByText('Ready', { exact: true })).toBeVisible();
  await row.getByRole('button', { name: 'Save account' }).click();
  await expect(row.getByText('Nothing was changed.')).toBeVisible();
  await page.reload();
  await openSetUp(page, 'Example Search');
  await expect(token).toHaveValue('');
  expect(await page.content()).not.toContain(secret);
  expect((await Promise.all(answers)).join('\n')).not.toContain(secret);
});

test('another account is added under a name, listed without its secret, and removed', async ({ page, openAs }) => {
  const secret = 'made-up-token-0815';
  await openAs('key', address);
  const row = await openSetUp(page, 'Example Search');
  const others = row.getByRole('region', { name: 'Other accounts' });
  const hint = 'Save another account of Example Search, such as one per client. A page that reads with Example Search asks which account to use.';
  await expect(others).toContainText(hint);
  await others.getByRole('button', { name: 'Add an account' }).click();
  const name = others.getByLabel(/^Name/);
  await name.fill(' ');
  await others.getByLabel('Access token').fill(secret);
  await others.getByRole('button', { name: 'Save account' }).click();
  await expect(name).toHaveAccessibleDescription(/^It must be filled in\./);
  await expect(name).toBeFocused();
  await name.fill('Clients');
  await others.getByRole('button', { name: 'Save account' }).click();
  await expect(others.getByText('Account added.')).toBeVisible();
  const listed = others.getByRole('listitem').filter({ hasText: 'Clients' });
  await expect(listed).toContainText(/Saved /);
  await expect(row.getByText('Needs setup')).toBeVisible();
  expect(await page.content()).not.toContain(secret);
  await listed.getByRole('button', { name: 'Remove account' }).click();
  const question = page.getByRole('dialog', { name: 'Remove the account Clients?' });
  await expect(question).toContainText('What was read with it stays, and nothing more is read with it.');
  await question.getByRole('button', { name: 'Remove account' }).click();
  await expect(others.getByText('Account removed.')).toBeVisible();
  await expect(others.getByRole('listitem')).toHaveCount(0);
});

test('the fields of the settings come from the manifest', async ({ page, openAs }) => {
  await openAs('key', address);
  const row = await openSetUp(page, 'Mail server');
  const limit = row.getByLabel('Mails a day');
  await expect(limit).toHaveValue('200');
  await expect(limit).toHaveAccessibleDescription('Optional More mails wait until the next day.');
  await expect(row.getByLabel('Connection')).toHaveValue('tls');
  await expect(row.getByLabel('Text below every mail')).toHaveValue('');
  await limit.fill('');
  await row.getByLabel('One mail a day instead of many').click();
  await row.getByLabel('Connection').selectOption('Encrypted after the greeting');
  await row.getByLabel('Text below every mail').fill('See you on the road.');
  const saving = page.waitForRequest((request) => request.method() === 'PUT');
  await row.getByRole('button', { name: 'Save settings' }).click();
  expect((await saving).postDataJSON()).toEqual({
    settings: { sender: 'Harbor Cafe', footer: 'See you on the road.', digest: true, security: 'starttls' },
  });
  await expect(row.getByText('Settings saved.')).toBeVisible();
  await row.getByLabel('Name of the sender').fill('Harbor');
  await expect(row.getByText('Settings saved.')).toHaveCount(0);
});

test('a wrong value is named at its field, and the check tells what it found', async ({ page, openAs }) => {
  await openAs('key', address);
  const row = await openSetUp(page, 'Mail server');
  const sender = row.getByLabel('Name of the sender');
  await sender.fill('Everybody');
  await row.getByRole('button', { name: 'Save settings' }).click();
  await expect(row.getByRole('alert')).toHaveText(/Some values are not right\. Correct them and save again\./);
  await expect(sender).toHaveAccessibleDescription('It must be the name of one sender.');
  await expect(sender).toBeFocused();
  await sender.fill('Nobody');
  await row.getByRole('button', { name: 'Save settings' }).click();
  await expect(row.getByText('Checking', { exact: true })).toBeVisible();
  await expect(row.getByRole('alert')).toHaveCount(0);
  await expect(row.getByText('Check failed')).toBeVisible({ timeout: 10_000 });
  await expect(row.getByText('The mail server does not know this sender.')).toBeVisible();
  await expect(sender).toHaveValue('Nobody');
  await sender.fill('Harbor Cafe');
  await row.getByRole('button', { name: 'Save settings' }).click();
  await expect(row.getByText('Ready', { exact: true })).toBeVisible({ timeout: 10_000 });
  await expect(row.getByText('The mail server takes mail from this sender.')).toBeVisible();
  await expect(row.getByText('The mail server does not know this sender.')).toHaveCount(0);
});

test('an account is removed only after a question', async ({ page, openAs }) => {
  await openAs('key', address);
  const row = await openSetUp(page, 'Mail server');
  await expect(row.getByLabel('Address of the server')).toHaveValue('mail.example.com');
  await row.getByRole('button', { name: 'Remove account' }).click();
  const question = page.getByRole('dialog', { name: 'Remove the account of Mail server?' });
  await question.getByRole('button', { name: 'Keep it' }).click();
  await expect(question).toHaveCount(0);
  await expect(row.getByLabel('Address of the server')).toHaveValue('mail.example.com');
  await row.getByRole('button', { name: 'Remove account' }).click();
  await question.getByRole('button', { name: 'Remove account' }).click();
  await expect(question).toHaveCount(0);
  await expect(row.getByText('Account removed.')).toBeVisible();
  await expect(row.getByLabel('Address of the server')).toHaveValue('');
  await expect(row.getByRole('button', { name: 'Remove account' })).toHaveCount(0);
  await expect(row.getByText('Needs setup')).toBeVisible();
  expect(await page.evaluate(() => document.activeElement?.tagName)).not.toBe('BODY');
});

test('one of several sets of credentials is enough', async ({ page, openAs }) => {
  await openAs('key', address);
  const row = rowOf(page, 'Example Model');
  await expect(row).toContainText('Works with an account of the operator. Save your own to use it instead.');
  await openSetUp(page, 'Example Model');
  await expect(row.getByRole('listitem')).toHaveText(['Access key', 'Client id and Client secret']);
  await row.getByLabel('Access key').fill('made-up-key');
  await row.getByRole('button', { name: 'Save account' }).click();
  await expect(row).not.toContainText('Works with an account of the operator.');
});

test('a link to a plugin opens its form', async ({ page, openAs }) => {
  await openAs('key', `${address}#plugin-mail-server`);
  await expect(rowOf(page, 'Mail server')).toBeFocused();
  await expect(page.getByRole('button', { name: 'Save settings' })).toHaveCount(1);
});

test('who is no owner reads the list and changes nothing', async ({ page, openAs }) => {
  await openAs('invited', address);
  await expect(rowOf(page, 'Alerts')).toContainText('On');
  await expect(rowOf(page, 'Folder of files')).toContainText('Off');
  await expect(rowOf(page, 'Mail server')).toContainText('Ready');
  await expect(page.getByRole('switch')).toHaveCount(0);
  await expect(page.getByText('Set up')).toHaveCount(0);
});

test('a visitor without an account has no such page', async ({ page, openAs }) => {
  await openAs('visitor', address);
  await expect(page.getByRole('region', { name: 'Modules' })).toHaveCount(0);
  await expect((await openFootMenu(page)).getByRole('link', { name: 'Settings' })).toHaveCount(0);
});

test('lists that cannot be read say so', async ({ page, openAs }) => {
  await openAs('settings-fail', address);
  await expect(page.getByRole('alert')).toHaveCount(2);
  await expect(page.getByRole('region', { name: 'Plugins' }).getByRole('alert')).toContainText('The server is busy.');
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`looks right wide and on a phone, in ${colorScheme}`, async ({ page, openAs, problems }, testInfo) => {
    await page.emulateMedia({ colorScheme });
    await openAs('key', address);
    await openSetUp(page, 'Mail server');
    await openSetUp(page, 'Example Model');
    await page.getByLabel('Name of the sender').fill('Everybody');
    await page.getByRole('button', { name: 'Save settings' }).click();
    await expect(page.getByText('It must be the name of one sender.')).toBeVisible();
    for (const size of [{ width: 1440, height: 900 }, phone]) {
      await page.setViewportSize(size);
      const width = await page.evaluate(() => document.documentElement.scrollWidth);
      expect(width).toBeLessThanOrEqual(size.width);
      const before = problems.length;
      await page.screenshot({ path: testInfo.outputPath(`modules-${colorScheme}-${size.width}.png`), fullPage: true });
      // In WebKit the test tool adds an empty style for each picture, and the content policy of the server refuses it.
      problems.splice(before);
    }
  });
}

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in the groups of modules in ${colorScheme}, wide and on a phone`, async ({ page, openAs }) => {
    await page.emulateMedia({ colorScheme });
    await openAs('all-modules', address);
    await expect(page.getByRole('list', { name: 'Behind every page' })).toBeVisible();
    await noSeriousFinding(page);
    await page.setViewportSize(phone);
    await noSeriousFinding(page);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(phone.width);
  });
}
