// SPDX-License-Identifier: Apache-2.0
// How the parts that ask a model and the mini-tool read: their contrast in both themes, and their width on a phone. With
// PINLER_CONTENT_SCREENSHOTS set to a folder, each situation is also kept as a picture.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const content = '/projects/harbor-cafe/content';
const api = '/api/v1/projects/harbor-cafe/content';
const hours = 'Opening hours that fill the chair';
const pictures = process.env.PINLER_CONTENT_SCREENSHOTS;
const sizes = { wide: { width: 1440, height: 900 }, phone: { width: 375, height: 812 } };

/** The frame of a mini-tool is cut off from the site, so a scan reaches it only as a frame of another origin. */
const withAFrame = { otherOrigins: true };

async function inBothThemes(page: Page, name: string, engine: string, frames = {}) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page, frames);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-writing-${name}-${theme}.png`, fullPage: true });
  }
}

const fitsTheScreen = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
const rowOf = (page: Page, panel: string, headline: string) =>
  page
    .getByRole('region', { name: panel, exact: true })
    .getByRole('listitem')
    .filter({ has: page.getByRole('heading', { name: headline, exact: true }) });

/** Opens the article with a mini-tool, and answers the panel of the tool once it runs. */
async function openTool(page: Page) {
  const listed: { id: string; title: string; revision: number }[] = await (await page.request.get(`${api}/articles`)).json();
  const article = listed.find(({ title }) => title === hours);
  const html = '<h2>What an empty chair costs</h2><label>Empty chairs a week <input type="number" value="4"></label><p>About 7280 a year</p>';
  const tool = { revision: article?.revision, title: 'No-show cost calculator', html, height: 220 };
  await page.request.put(`${api}/articles/${article?.id}/tool`, { data: tool });
  await page.reload();
  const row = rowOf(page, 'Articles', hours);
  await row.getByRole('button', { name: 'Open' }).click();
  const panel = row.getByRole('region', { name: 'Mini-tool' });
  await expect(panel.frameLocator('iframe').getByText('About 7280 a year')).toBeVisible();
  return panel;
}

test.beforeEach(async ({ page }) => {
  // Each test reads the whole page twice for its contrast, which takes long on a busy machine.
  test.slow();
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

for (const width of ['wide', 'phone'] as const) {
  test(`asking for an article, and an attempt that failed, read in both themes and fit the screen, ${width}`, async ({
    page,
    openAs,
  }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('content', content);
    await page.request.post('/stand-in/written', { data: { project: 'harbor-cafe', failed: true } });
    await page.reload();
    await expect(page.getByText(/^The last attempt failed\./)).toBeVisible();
    const row = rowOf(page, 'Writing queue', 'How to cut no-shows at a salon');
    await row.getByRole('button', { name: 'Add article' }).click();
    await expect(row.getByText(/^One attempt uses at most/)).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `ask-${width}`, testInfo.project.name);
  });

  test(`a mini-tool with its code, above the approval, reads in both themes and fits the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('content', content);
    const tool = await openTool(page);
    await tool.getByText(/^Code of the tool/).click();
    await expect(tool.locator('pre')).toBeVisible();
    await expect(rowOf(page, 'Articles', hours).getByRole('button', { name: 'Approve version 3' })).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `tool-${width}`, testInfo.project.name, withAFrame);
  });

  test(`the form of a mini-tool and its price read in both themes and fit the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('content', content);
    const tool = await openTool(page);
    await tool.getByRole('button', { name: 'Change the tool' }).click();
    await expect(tool.getByLabel('Tool in HTML')).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `tool-form-${width}`, testInfo.project.name, withAFrame);
    await tool.getByRole('button', { name: 'Write it for me' }).click();
    await tool.getByLabel('What the tool does').fill('A tip calculator for salon bookings');
    await tool.getByRole('button', { name: 'See what it uses' }).click();
    await expect(tool.getByRole('group', { name: 'What writing the tool uses' })).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `tool-price-${width}`, testInfo.project.name, withAFrame);
  });
}
