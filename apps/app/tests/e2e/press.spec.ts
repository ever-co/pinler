// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const press = '/projects/harbor-cafe/press';

test('a press release is written, saved and checked', async ({ page, openAs }) => {
  await openAs('account', press);
  await expect(page.getByText('No press releases yet')).toBeVisible();
  await page.getByLabel('What do you announce?').selectOption('version');
  await page.getByRole('button', { name: 'Start a release' }).click();

  const approve = page.getByRole('button', { name: 'Approve the release' });
  const about = 'Harbor Menu serves the menu, prices and opening hours of a cafe as JSON, kept in step with the counter.';
  await expect(page.getByLabel('About the product or company')).toHaveValue(about);
  await expect(page.getByText('To fix: Write a headline.')).toBeVisible();
  await expect(approve).toBeDisabled();
  await noSeriousFinding(page);

  await page.getByLabel('City').fill('Lyon');
  await page.getByLabel('Release date').fill('2026-12-15');
  await page.getByLabel('Headline').fill('Harbor Menu 2.0 reads opening hours');
  await expect(page.getByText(/^35 of 120$/)).toBeVisible();
  await page.getByRole('textbox', { name: /^Text/ }).fill('Harbor Menu 2.0 is out today.');
  await expect(page.getByText('6 words')).toBeVisible();
  await page.getByRole('button', { name: 'Add a quote' }).click();
  const quote = page.getByRole('group', { name: 'Quote 1' });
  await quote.getByLabel('Their words').fill('We moved every menu to the new hours in a day.');
  await quote.getByRole('textbox', { name: 'Speaker' }).fill('Dana Ortiz');
  await quote.getByRole('textbox', { name: 'Role' }).fill('CTO, Example Salons');
  await page.getByLabel('Press contact').fill('Marie Laurent');
  await page.getByLabel('Contact e-mail').fill('press@harbor-cafe.example.com');
  await expect(page.getByText('Save to check your edits.')).toBeVisible();
  await page.getByRole('button', { name: 'Save the release' }).click();
  await expect(page.getByText('To fix: Confirm that Dana Ortiz agreed to be quoted with these words.')).toBeVisible();
  await expect(page.getByText('Worth a look: The text has 6 words. Most outlets expect 200 to 800.')).toBeVisible();
  await expect(approve).toBeDisabled();
  await expect(page.getByText('Fix the check marked to fix, then approve.')).toBeVisible();
});

test('a release changed elsewhere since it was opened shows the newest text and asks to edit again', async ({ page, openAs }) => {
  await openAs('account', press);
  await page.getByRole('button', { name: 'Start a release' }).click();
  await expect(page.getByText('To fix: Write a headline.')).toBeVisible();

  const releases = '/api/v1/projects/harbor-cafe/press-releases';
  const listed = await page.request.get(`${releases}?state=draft`);
  const [release] = (await listed.json()).releases;
  const elsewhere = await page.request.patch(`${releases}/${release.id}`, {
    data: { revision: release.revision, headline: 'Harbor Menu opens in Lyon' },
  });
  expect(elsewhere.ok()).toBe(true);

  await page.getByLabel('City').fill('Lyon');
  await page.getByRole('button', { name: 'Save the release' }).click();
  await expect(
    page.getByText('Someone changed this release since you opened it. It shows the latest version now: make your edits again.'),
  ).toBeVisible();
  await expect(page.getByLabel('Headline')).toHaveValue('Harbor Menu opens in Lyon');
  await expect(page.getByLabel('City')).toHaveValue('');
});

/** A release started on the page and made complete through the API, as another tab would; `confirmed` is whether its speaker agreed. */
async function completeRelease(page: Page, openAs: (scene: 'account', address?: string) => Promise<void>, confirmed: boolean) {
  await openAs('account', press);
  await page.getByRole('button', { name: 'Start a release' }).click();
  await expect(page.getByText('To fix: Write a headline.')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Where to send it' })).toHaveCount(0);
  const releases = '/api/v1/projects/harbor-cafe/press-releases';
  const [release] = (await (await page.request.get(`${releases}?state=draft`)).json()).releases;
  const quote = { text: 'We moved every menu to the new hours in a day.', speaker: 'Dana Ortiz', role: 'CTO, Example Salons', confirmed };
  const complete = {
    revision: release.revision,
    headline: 'Harbor Menu 2.0 reads opening hours',
    city: 'Lyon',
    releaseDate: '2026-12-15',
    body: 'Harbor Menu 2.0 is out today.',
    contactName: 'Marie Laurent',
    contactEmail: 'press@harbor-cafe.example.com',
    quotes: [quote],
  };
  const saved = await page.request.patch(`${releases}/${release.id}`, { data: complete });
  expect(saved.ok()).toBe(true);
  return { address: `${releases}/${release.id}`, contentHash: (await saved.json()).contentHash as string };
}

const openRelease = (page: Page) => page.getByRole('button', { name: 'Open Harbor Menu 2.0 reads opening hours' }).click();

/** A complete release that is approved, then opened on the page. `followed` are the pages it is known to have gone live on. */
async function approvedRelease(page: Page, openAs: (scene: 'account', address?: string) => Promise<void>, followed: string[] = []) {
  const { address, contentHash } = await completeRelease(page, openAs, true);
  const approved = await page.request.post(`${address}/approve`, { data: { contentHash } });
  expect(approved.ok()).toBe(true);
  for (const url of followed) {
    const added = await page.request.post(`${address}/pickups`, { data: { url } });
    expect(added.ok()).toBe(true);
  }
  await page.reload();
  await page.getByLabel(/^Show/).selectOption('approved');
  await openRelease(page);
}

test('a release with a quote nobody agreed to is approved once the speaker agrees', async ({ page, openAs }) => {
  await completeRelease(page, openAs, false);
  await page.reload();
  await openRelease(page);
  const approve = page.getByRole('button', { name: 'Approve the release' });
  const quote = page.getByRole('group', { name: 'Quote 1' });
  await expect(page.getByText('To fix: Confirm that Dana Ortiz agreed to be quoted with these words.')).toBeVisible();
  await expect(approve).toBeDisabled();

  const desktop = page.viewportSize();
  await page.setViewportSize({ width: 375, height: 800 });
  const box = await quote.getByRole('checkbox').boundingBox();
  const label = await quote.locator('label', { has: page.getByRole('checkbox') }).boundingBox();
  expect(label?.height).toBeLessThan(60);
  expect((box?.y ?? 0) + (box?.height ?? 0) / 2).toBeCloseTo((label?.y ?? 0) + (label?.height ?? 0) / 2, 0);
  if (desktop) await page.setViewportSize(desktop);
  await quote.getByRole('checkbox').check();
  await page.getByRole('button', { name: 'Save the release' }).click();
  await expect(approve).toBeEnabled();
  await approve.click();
  await expect(page.getByText('You approved this text. Copy it to send it.')).toBeVisible();
  const text = page.locator('pre');
  await expect(text).toContainText(/^LYON, December 15, 2026: Harbor Menu 2\.0 is out today\.$/m);
});

test('an approved release is exported, archived and brought back', async ({ page, openAs }) => {
  await approvedRelease(page, openAs);
  const text = page.locator('pre');
  await page.getByLabel('Format').selectOption('markdown');
  await expect(text).toContainText(/^# Harbor Menu 2\.0 reads opening hours$/m);
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download' }).click();
  expect((await download).suggestedFilename()).toBe('press-release-harbor-menu-2-0-reads-opening-hours.md');

  await page.getByRole('button', { name: 'Archive' }).click();
  await expect(page.getByText('Harbor Menu 2.0 reads opening hours is archived. Show archived releases to bring it back.')).toBeVisible();
  // The counts are read again after the archive; the choice waits for them.
  await expect(page.getByLabel(/^Show/)).toContainText(/Archived \(1\)/);
  await page.getByLabel(/^Show/).selectOption('archived');
  await page.getByRole('button', { name: 'Open Harbor Menu 2.0 reads opening hours' }).click();
  await expect(page.getByText('This release is archived. Restore it to change or approve it.')).toBeVisible();
  await page.getByRole('button', { name: 'Restore' }).click();
  await expect(page.getByText('You approved this text. Copy it to send it.')).toBeVisible();
  await expect(page.getByLabel(/^Show/)).toHaveValue('approved');
});

test('an approved release names the news services to send it on, with their prices and rules', async ({ page, openAs }) => {
  await approvedRelease(page, openAs);
  const outlets = page.getByRole('list', { name: 'News services' });
  await expect(page.getByRole('heading', { name: 'Where to send it' })).toBeVisible();
  await expect(outlets.getByRole('listitem')).toHaveCount(2);
  await expect(outlets.getByRole('listitem').first()).toContainText('$99 a release · Generated text must be said');
  await expect(outlets.getByText('Say when a tool wrote the text.')).toBeVisible();
  await expect(outlets.getByRole('link', { name: 'Send on News Wire' })).toHaveAttribute('href', 'https://news-wire.example.com/send');
  await expect(outlets.getByRole('listitem').nth(1)).toContainText('Free · Generated text allowed');
  await noSeriousFinding(page);
});

const newsWirePage = 'https://news-wire.example.com/releases/harbor-menu-2';
const dailyPage = 'https://daily.test/tech/harbor-menu';
const followedRows = (page: Page) => page.getByRole('list', { name: 'Pages that carry the release' }).getByRole('listitem');

test('the pages an approved release went live on are read and ranked by their sites', async ({ page, openAs }) => {
  await approvedRelease(page, openAs, [newsWirePage, 'https://quiet.test/today', 'https://gone.example.com/harbor']);
  const rows = followedRows(page);
  await expect(rows).toHaveCount(3);
  await page.getByLabel('Page address').fill(dailyPage);
  await page.getByRole('button', { name: 'Follow the page' }).click();
  await expect(page.getByRole('link', { name: 'daily.test' })).toBeVisible();
  await expect(rows).toHaveCount(4);
  await expect(rows.nth(0)).toContainText('daily.test');
  await expect(rows.nth(0)).toContainText('Carries the release · Links to the product · 900 referring domains');
  await expect(rows.nth(1)).toContainText('Links to the product (nofollow) · 120 referring domains');
  await expect(rows.nth(2)).toContainText('Does not name the release · No link to the product · 40 referring domains');
  await expect(rows.nth(3)).toContainText('Page gone · No link to the product · Referring domains not measured');
  await expect(page.getByText('AI answers recorded in this project in the last 90 days cited 1 of these 4 pages.')).toBeVisible();
  await expect(rows.nth(0)).toContainText('Cited 5 times in AI answers (ChatGPT, Perplexity)');
  await expect(rows.nth(0)).toContainText('Asked: Where do cafes publish their menu for apps?');
  await expect(rows.nth(1)).not.toContainText('AI answers');
  await noSeriousFinding(page);
});

test('a page is followed once, leaves the list when it is dropped, and the others are read again', async ({ page, openAs }) => {
  await approvedRelease(page, openAs, [newsWirePage, dailyPage]);
  const rows = followedRows(page);
  await page.getByLabel('Page address').fill(dailyPage);
  await page.getByRole('button', { name: 'Follow the page' }).click();
  await expect(page.getByText('This page is followed for the release already.')).toBeVisible();
  await expect(rows).toHaveCount(2);
  await rows.nth(1).getByRole('button', { name: 'Stop following' }).click();
  await expect(rows).toHaveCount(1);
  await page.getByRole('button', { name: 'Read the pages again' }).click();
  await expect(rows.nth(0)).toContainText('daily.test');
});

test('the journalists of a topic are read from the articles the news search finds, or from pasted addresses', async ({ page, openAs }) => {
  await openAs('account', press);
  const panel = page.getByRole('region', { name: 'Journalists' });
  await panel.getByLabel('Topic').fill('cafe opening hours');
  await panel.getByRole('button', { name: 'Search the news' }).click();
  const found = panel.getByRole('list', { name: 'Journalists who wrote the articles' }).getByRole('listitem');
  await expect(found).toHaveCount(2);
  await expect(found.nth(0)).toContainText('Dana Ortiz');
  await expect(found.nth(0)).toContainText('daily.test · 2 articles');
  await expect(found.nth(0).getByRole('link', { name: 'Author page' })).toHaveAttribute('href', 'https://daily.test/authors/dana-ortiz');
  await expect(found.nth(0).getByRole('link', { name: 'Cafes read their opening hours' })).toHaveAttribute(
    'href',
    'https://daily.test/tech/cafes-read-hours',
  );
  await expect(found.nth(1)).toContainText('Lee Park');
  await expect(panel.getByText('2 articles named no author or could not be read.')).toBeVisible();
  await noSeriousFinding(page);

  await panel.getByLabel('Topic').fill('nothing');
  await panel.getByRole('button', { name: 'Search the news' }).click();
  await expect(panel.getByText('The news search found no articles on this topic.')).toBeVisible();
  await expect(found).toHaveCount(0);

  await panel.getByLabel('Or paste article addresses, one a line').fill('https://trade-news.example.com/2026/hours\nnot an address\nhttps://quiet.test/today');
  await panel.getByRole('button', { name: 'Read the articles' }).click();
  await expect(found).toHaveCount(1);
  await expect(found.nth(0)).toContainText('Lee Park');
  await expect(panel.getByText('1 article named no author or could not be read.')).toBeVisible();
});
