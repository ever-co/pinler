// SPDX-License-Identifier: Apache-2.0
// The agency reports of a project: an agency makes one, a client approves its counts under a name it chooses and takes
// that back, and a link shows the sources picked for it.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const phone = { width: 375, height: 812 };
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;
const agency = '/projects/harbor-cafe/agency-reports';
const client = '/projects/green-bikes/agency-reports';

const region = (page: Page, name: string) => page.getByRole('region', { name, exact: true });

async function capture(page: Page, name: string, engine: string) {
  for (const [size, viewport] of [['desktop', { width: 1440, height: 900 }], ['phone', phone]] as const) {
    await page.setViewportSize(viewport);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0);
    for (const theme of ['light', 'dark'] as const) {
      await page.emulateMedia({ colorScheme: theme });
      await noSeriousFinding(page);
      if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${size}-${theme}.png`, fullPage: true });
    }
  }
}

test('a client approves its counts for a new report and takes them back', async ({ page, openAs }) => {
  await openAs('key', agency);
  await page.getByLabel('Public report title').fill('Spring review');
  await page.getByRole('button', { name: 'Create agency report' }).click();
  await expect(page.getByLabel('Managed report')).toHaveValue(/./);
  await expect(page.getByText('No project has approved a source for this report.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Issue shared link' })).toBeDisabled();
  await page.getByRole('button', { name: 'Create invitation' }).click();
  const code = await page.getByLabel('Invitation code', { exact: true }).inputValue();
  expect(code).toMatch(/^pinv_/);

  await page.goto(client);
  const given = region(page, 'This project’s approvals');
  await expect(given).toContainText('This project has no active agency approvals.');
  await given.getByLabel('Source invitation code').fill(code);
  await given.getByRole('button', { name: 'Review invitation' }).click();
  await expect(given.getByRole('heading', { name: 'Spring review' })).toBeVisible();
  await expect(given.getByText('Managing project · harbor-cafe.example.com')).toBeVisible();
  const approve = given.getByRole('button', { name: 'Approve project coverage' });
  await given.getByLabel('Shared project label').fill('Bike shop');
  await expect(approve).toBeDisabled();
  await given.getByRole('checkbox', { name: /I approve sharing/ }).check();
  await approve.click();
  const withdraw = given.getByRole('button', { name: 'Withdraw approval for Bike shop' });
  await expect(withdraw).toBeVisible();
  await expect(given.getByText('Shared label · Bike shop')).toBeVisible();

  await withdraw.click();
  await expect(given).toContainText('This project has no active agency approvals.');
});

test('a code opens its report until it is replaced or revoked, and a source approved meanwhile is read again', async ({ page, openAs }) => {
  await openAs('key', agency);
  const invite = region(page, 'Invite project owners');
  const code = invite.getByLabel('Invitation code', { exact: true });
  await invite.getByRole('button', { name: 'Create invitation' }).click();
  const first = await code.inputValue();
  await invite.getByRole('button', { name: 'Replace invitation' }).click();
  await expect(code).not.toHaveValue(first);
  const second = await code.inputValue();

  const owner = await page.context().newPage();
  await owner.goto(client);
  const given = region(owner, 'This project’s approvals');
  const review = async (sent: string) => {
    await given.getByLabel('Source invitation code').fill(sent);
    await given.getByRole('button', { name: 'Review invitation' }).click();
  };
  await review(first);
  await expect(given.getByRole('alert')).toHaveText('Source invitation is unavailable.');
  await review(second);
  await given.getByLabel('Shared project label').fill('Bike shop');
  await given.getByRole('checkbox', { name: /I approve sharing/ }).check();
  await given.getByRole('button', { name: 'Approve project coverage' }).click();
  await expect(given.getByText('Shared label · Bike shop')).toBeVisible();

  const share = region(page, 'Share approved counts');
  await expect(share.getByRole('checkbox', { name: 'North region' })).toBeVisible();
  await expect(share.getByRole('checkbox', { name: 'Bike shop' })).toHaveCount(0);
  await share.getByRole('button', { name: 'Refresh approved sources' }).click();
  await expect(share.getByRole('checkbox', { name: 'Bike shop' })).toBeVisible();

  await invite.getByRole('button', { name: 'Revoke invitation' }).click();
  await expect(code).toHaveCount(0);
  await expect(invite.getByRole('button', { name: 'Create invitation' })).toBeVisible();
  await review(second);
  await expect(given.getByRole('alert')).toHaveText('Source invitation is unavailable.');
});

test('a link shows the sources picked for it until it is revoked', async ({ page, openAs }, testInfo) => {
  await openAs('key', agency);
  const share = region(page, 'Share approved counts');
  await share.getByRole('checkbox', { name: 'North region' }).check();
  await share.getByRole('checkbox', { name: 'Online store' }).check();
  await share.getByLabel('Link lifetime').selectOption('30 days');
  await share.getByRole('button', { name: 'Issue shared link' }).click();
  const link = await share.getByLabel('Shared link', { exact: true }).inputValue();
  expect(link).toMatch(/\/shared\/agency\/[0-9a-f-]+#pshr_/);
  await expect(share.getByText(/^Shared link expiry · /)).toBeVisible();
  await capture(page, 'agency-reports', testInfo.project.name);

  const reader = await page.context().newPage();
  await reader.goto(link);
  await expect(reader.getByText('2 approved sources')).toBeVisible();
  await expect(reader.getByText('South region')).toHaveCount(0);
  await share.getByRole('button', { name: 'Revoke shared link' }).click();
  await expect(share.getByRole('button', { name: 'Revoke shared link' })).toHaveCount(0);
  await reader.getByRole('button', { name: 'Refresh coverage' }).click();
  await expect(reader.getByRole('alert')).toHaveText('The shared report is unavailable. Its owner can issue a fresh link.');
});

test('a code that opens nothing says so', async ({ page, openAs }) => {
  await openAs('key', client);
  await page.getByLabel('Source invitation code').fill(`pinv_${'z'.repeat(43)}`);
  await page.getByRole('button', { name: 'Review invitation' }).click();
  await expect(page.getByRole('alert')).toHaveText('Source invitation is unavailable.');
});
