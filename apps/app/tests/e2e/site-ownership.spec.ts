// SPDX-License-Identifier: Apache-2.0
// The panel "Site ownership" at the end of the overview: what the owner of a site puts there, and what a check found.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const overview = '/projects/harbor-cafe/overview';
const panel = (page: Page) => page.getByRole('region', { name: 'Site ownership' });
const check = (page: Page) => panel(page).getByRole('button', { name: 'Check now' });
const value = 'pinler-site-verification=T0kenOfTwentyFourSigns00';
const tag = '<meta name="pinler-site-verification" content="T0kenOfTwentyFourSigns00">';

test('a site nobody checked shows the record and the tag to copy', async ({ page, openAs }) => {
  await page.addInitScript(() => {
    const writeText = async (copied: string) => {
      Object.assign(window, { copied });
    };
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  });
  await openAs('account', overview);
  await expect(panel(page).getByText('Not proven')).toBeVisible();
  await expect(panel(page).getByText(/^Prove you run .+ with one of these, then check\.$/)).toBeVisible();
  await expect(panel(page).getByText(value, { exact: true })).toBeVisible();
  await expect(panel(page).getByText(tag, { exact: true })).toBeVisible();
  const copied = () => page.evaluate(() => (window as { copied?: string }).copied);
  await panel(page).getByRole('button', { name: 'Copy the value' }).click();
  expect(await copied()).toBe(value);
  await panel(page).getByRole('button', { name: 'Copy the tag' }).click();
  expect(await copied()).toBe(tag);
});

test('a check says what is missing and the next one that the site is proven', async ({ page, openAs }) => {
  await openAs('account', overview);
  await check(page).click();
  await expect(panel(page).getByText('The last check, on Dec 20, 2026, found neither proof.')).toBeVisible();
  await expect(panel(page).getByRole('listitem')).toHaveText([
    /do not include pinler-site-verification=T0kenOfTwentyFourSigns00 yet\. DNS changes can take an hour\.$/,
    /has no pinler-site-verification meta tag with this project's token\.$/,
  ]);
  await check(page).click();
  await expect(panel(page).getByText(/^You proved you run .+ with a DNS record, on Dec 20, 2026\.$/)).toBeVisible();
  await expect(panel(page).getByText('Proven', { exact: true })).toBeVisible();
  await expect(panel(page).getByText('Keep the record or the tag: each check reads it again.')).toBeVisible();
  await expect(panel(page).getByText('Pinler checks every week by itself.')).toBeVisible();
  await expect(panel(page).getByRole('listitem')).toHaveCount(0);
  await expect(panel(page).getByText(value, { exact: true })).toHaveCount(0);
});

test('a proof stays when a check cannot look, and the page says when it was last seen', async ({ page, openAs }) => {
  await openAs('account', overview);
  await check(page).click();
  await expect(panel(page).getByRole('listitem')).toHaveCount(2);
  await check(page).click();
  await expect(panel(page).getByText('Proven', { exact: true })).toBeVisible();
  await check(page).click();
  await expect(
    panel(page).getByText('The last check, on Dec 23, 2026, could not look, so your proof stays. A check last saw it on Dec 20, 2026.'),
  ).toBeVisible();
  await expect(panel(page).getByRole('listitem')).toHaveText([/^DNS did not answer for .+\. Try again in a few minutes\.$/]);
  await expect(panel(page).getByText('Proven', { exact: true })).toBeVisible();
});

test('the demo shows the proof and refuses the check', async ({ page, openAs }) => {
  await openAs('demo', overview);
  await expect(panel(page).getByText(value, { exact: true })).toBeVisible();
  await check(page).click();
  const refused = panel(page).getByRole('alert');
  await expect(refused).toHaveText('The demo does not read outside sites. Open your own workspace to read this page.');
  await expect(panel(page).getByText('Not proven')).toBeVisible();
});

test('somebody who only reads sees what is missing and starts no check', async ({ page, openAs }) => {
  await openAs('invited', overview);
  await expect(panel(page).getByText('Not proven')).toBeVisible();
  await expect(panel(page).getByText(value, { exact: true })).toBeVisible();
  await expect(check(page)).toHaveCount(0);
});

test('beside Ever SI the record and the tag stay inside the panel', async ({ page, openAs }, info) => {
  await page.setViewportSize({ width: 1200, height: 900 });
  await openAs('account', overview);
  await page.getByRole('navigation', { name: 'Project navigation' }).getByRole('button', { name: 'Ever SI', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Close Ever SI' })).toBeVisible();
  await expect(panel(page).getByText(tag, { exact: true })).toBeVisible();
  const overflow = await panel(page).evaluate((element) => element.scrollWidth - element.clientWidth);
  expect(overflow, 'nothing runs out of the panel').toBeLessThanOrEqual(0);
  await panel(page).screenshot({ path: info.outputPath('site-ownership-beside-ever-si-1200.png') });
});

for (const scheme of ['light', 'dark'] as const) {
  for (const width of [1440, 375]) {
    test(`the panel reads well at ${width} px, ${scheme}`, async ({ page, openAs }, info) => {
      await page.emulateMedia({ colorScheme: scheme });
      await page.setViewportSize({ width, height: 900 });
      await openAs('account', overview);
      const capture = async (state: string) => {
        await panel(page).scrollIntoViewIfNeeded();
        await noSeriousFinding(page);
        const path = info.outputPath(`site-ownership-${state}-${scheme}-${width}.png`);
        await panel(page).screenshot({ path });
        const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        expect(overflow, 'nothing runs out of the page').toBeLessThanOrEqual(0);
      };
      await expect(panel(page).getByText('Not proven')).toBeVisible();
      await check(page).click();
      await expect(panel(page).getByRole('listitem')).toHaveCount(2);
      await capture('missing');
      await check(page).click();
      await expect(panel(page).getByText('Proven', { exact: true })).toBeVisible();
      await capture('proven');
      await check(page).click();
      await expect(panel(page).getByRole('listitem')).toHaveCount(1);
      await capture('not-looked');
    });
  }
}
