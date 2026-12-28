// SPDX-License-Identifier: Apache-2.0
// The page Reports: the questions of a report with the evidence behind each, and how all answers to questions cite.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const phone = { width: 375, height: 812 };
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;
const harbor = '/projects/harbor-cafe/reports';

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

test('a report shows its questions, and each answer leads to the finding that proves it', async ({ page, openAs }, testInfo) => {
  await openAs('key', harbor);
  await expect(page.getByRole('heading', { level: 2, name: 'Answer topic gaps' })).toBeVisible();
  const group = page.getByRole('article').filter({ hasText: 'Where can I get breakfast near the harbor?' });
  await expect(group).toContainText('6 eligible samples');
  await expect(group.getByRole('listitem')).toHaveCount(3);
  const citation = group.getByRole('link', { name: 'Citation from pier-kitchen.example.com' }).first();
  await expect(citation).toHaveAttribute('href', /\/runs\/[^#]+#finding-2$/);
  await expect(page.getByRole('listitem').filter({ hasText: 'Project cited' })).toContainText('9');
  await capture(page, 'reports', testInfo.project.name);

  await group.getByRole('button', { name: 'Next evidence' }).click();
  await expect(group.getByText(/^4–6 of 6$/)).toBeVisible();
  await expect(group.getByRole('button', { name: 'Next evidence' })).toBeDisabled();
  await group.getByRole('button', { name: 'Previous evidence' }).click();
  await expect(group.getByText(/^1–3 of 6$/)).toBeVisible();
  // The agency reports are the other tab of the area.
  const tabs = page.getByRole('navigation', { name: 'Reports, pages' });
  await tabs.getByRole('link', { name: 'Agency reports' }).click();
  await expect(page).toHaveURL(/\/agency-reports$/);
  await tabs.getByRole('link', { name: 'Reports', exact: true }).click();
  await expect(page.getByRole('heading', { level: 2, name: 'Answer topic gaps' })).toBeVisible();
});

test('another report is chosen, its topics come in pages, and a citation opens the finding it names', async ({ page, openAs }) => {
  await openAs('key', harbor);
  const report = page.getByRole('combobox', { name: 'Report', exact: true });
  await report.selectOption('Source availability');
  await expect(page.getByRole('heading', { level: 2, name: 'Source availability' })).toBeVisible();
  const topics = page.getByRole('article');
  await expect(topics).toHaveCount(20);
  await expect(topics.filter({ hasText: 'bagel' }).first()).toContainText('Another assistant · 1 eligible sample');
  const pages = page.getByRole('navigation', { name: 'Pages of topics' });
  await expect(pages).toContainText(/1–20 of 24/);
  await pages.getByRole('button', { name: 'Next topics' }).click();
  await expect(topics).toHaveCount(4);
  await expect(pages).toContainText(/21–24 of 24/);
  await expect(pages.getByRole('button', { name: 'Next topics' })).toBeDisabled();
  await pages.getByRole('button', { name: 'Previous topics' }).click();
  await expect(topics).toHaveCount(20);

  await report.selectOption('Answer topic gaps');
  await page.getByRole('link', { name: 'Citation from morning-table.example.com' }).click();
  await expect(page).toHaveURL(/\/runs\/[^#]+#finding-2$/);
  await expect(page.locator('#finding-2')).toBeFocused();
});

test('a project without such answers says so', async ({ page, openAs }) => {
  await openAs('key', '/projects/green-bikes/reports');
  await expect(page.getByText('No observed questions meet this report’s evidence requirements.')).toBeVisible();
});
