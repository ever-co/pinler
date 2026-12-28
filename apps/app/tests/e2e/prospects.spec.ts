// SPDX-License-Identifier: Apache-2.0
// The prospects of a project with its targeting and its blocked sites. The first tests walk the steps of the old app;
// the answers it needs are recorded in the stand-in, where the old one ran an import.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const mentions = '/projects/harbor-cafe/mentions';
const targetingPath = '/api/v1/projects/harbor-cafe/outreach/targeting';

const panelOf = (page: Page) => page.getByRole('region', { name: 'Prospects', exact: true });
const rowOf = (page: Page, words: string) => panelOf(page).locator('li', { hasText: words }).first();

async function capture(page: Page, prompt: string, citations: string[]) {
  const recorded = await page.request.post('/stand-in/answers', { data: { project: 'harbor-cafe', prompt, citations } });
  expect(recorded.ok()).toBe(true);
}

/** Two answers of the project that cite pages, one of them of a competitor. */
async function answered(page: Page) {
  const competitors = await page.request.put('/api/v1/projects/harbor-cafe/buyer-questions', {
    data: { revision: 0, questions: [], competitors: ['rival.example'] },
  });
  expect(competitors.ok()).toBe(true);
  await capture(page, 'Which salon booking app is best?', [
    'https://blog.example.invalid/best-booking',
    'https://rival.example/pricing',
    'https://harbor-cafe.example.com/features',
  ]);
  await capture(page, 'How do I cut salon no-shows?', ['https://blog.example.invalid/best-booking', 'https://news.example.invalid/salons']);
}

test('finds prospects in cited pages, skips one and reopens it', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await answered(page);

  await page.goto(mentions);
  const panel = panelOf(page);
  await expect(panel.getByText('No prospects yet')).toBeVisible();
  await panel.getByRole('button', { name: 'Find prospects' }).click();
  await expect(panel.getByText('Found 2 new prospects.')).toBeVisible();
  await expect(panel.getByText(/1–2 of 2/)).toBeVisible();

  const blog = rowOf(page, 'blog.example.invalid/best-booking');
  await expect(blog.getByText('Answers cite it for 2 buyer questions')).toBeVisible();
  await blog.getByRole('button', { name: 'Shortlist' }).click();
  await expect(blog.getByText('Read the page first, so Pinler knows it is live and does not link you yet.')).toBeVisible();

  const news = rowOf(page, 'news.example.invalid/salons');
  await news.getByRole('button', { name: 'Skip' }).click();
  await news.getByLabel('Why skip it').fill('Not about salons');
  await news.getByRole('button', { name: 'Skip it' }).click();
  await expect(panel.getByText('Skipped news.example.invalid/salons. It is under Skipped now.')).toBeVisible();
  await expect(panel.getByText(/1–1 of 1/)).toBeVisible();
  await panel.getByLabel('Show').selectOption('skipped');
  await expect(panel.getByText('Skipped: Not about salons')).toBeVisible();
  await panel.getByRole('button', { name: 'Reopen' }).click();
  await expect(panel.getByText('No skipped prospects match.')).toBeVisible();
  await panel.getByLabel('Show').selectOption('open');
});

test('imports addresses, and reads one', async ({ page, openAs }) => {
  await openAs('mentions', mentions);
  const panel = panelOf(page);
  await panel.getByText('Import addresses', { exact: true }).click();
  await panel.getByLabel(/^Page addresses or sites, one per line/).fill('http://old.example.invalid/list\nnot an address');
  await panel.getByLabel('Where they come from (optional)').fill('A newsletter list');
  await panel.getByRole('button', { name: 'Import', exact: true }).click();
  await expect(panel.getByText(/Added 1 prospect\. Refused 1 line:/)).toBeVisible();
  await expect(panel.getByText(/not an address: Not a web address\./)).toBeVisible();
  const old = rowOf(page, 'old.example.invalid/list');
  await expect(old.getByText('A newsletter list', { exact: true })).toBeVisible();
  await old.getByRole('button', { name: 'Read the page' }).click();
  await expect(old.getByRole('link', { name: 'old.example.invalid/list' })).toHaveAttribute('href', 'https://old.example.invalid/list');
  await expect(
    old.getByText('The page could not be read: its site refused, took too long or sent something other than a web page.'),
  ).toBeVisible();
  await expect(old.getByRole('button', { name: 'Read again' })).toBeVisible();
});

test('keeps the targeting', async ({ page, openAs }) => {
  await openAs('mentions', mentions);
  const panel = panelOf(page);
  await panel.getByText('Targeting', { exact: true }).click();
  await panel.getByRole('checkbox', { name: 'Ranks as a list' }).check();
  await panel.getByLabel('Languages to keep').fill('en, FR');
  await panel.getByRole('button', { name: 'Save targeting' }).click();
  await expect(panel.getByText('Targeting saved.')).toBeVisible();
  await expect(panel.getByLabel('Languages to keep')).toHaveValue('en, FR');
  await expect(panel.getByRole('checkbox', { name: 'Ranks as a list' })).toBeChecked();
});

test('skips the prospects of a blocked site, and unblocks it', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await answered(page);
  const found = await page.request.post('/api/v1/projects/harbor-cafe/prospects/refresh');
  expect(found.ok()).toBe(true);
  await page.goto(mentions);
  const panel = panelOf(page);
  await expect(panel.getByText(/1–2 of 2/)).toBeVisible();
  await panel.getByText('Targeting', { exact: true }).click();
  await panel.getByLabel('Sites never to approach, one per line').fill('example.invalid');
  await panel.getByRole('button', { name: 'Block', exact: true }).click();
  await expect(panel.getByText('Skipped 2 prospects on the blocked sites.')).toBeVisible();
  await expect(panel.getByText('No open prospects match.')).toBeVisible();
  await panel.getByRole('button', { name: 'Unblock example.invalid' }).click();
  await expect(panel.getByText('No site is blocked.')).toBeVisible();
});

test('a prospect says why it is one, and offers what its state allows', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  const panel = panelOf(page);
  const names = async (words: string) => rowOf(page, words).getByRole('button').allInnerTexts();
  await expect(panel.getByLabel('Show').getByRole('option')).toHaveText(['Open (4)', /^Shortlisted \(1\)$/, /^Skipped \(1\)$/]);
  await expect(panel.getByText(/1–4 of 4/)).toBeVisible();

  const blog = rowOf(page, 'The 12 best booking apps for salons');
  const reasons = blog.getByRole('list', { name: 'Why it is a prospect' }).getByRole('listitem');
  await expect(reasons).toHaveCount(2);
  await expect(reasons.first().getByRole('link', { name: 'Evidence' })).toHaveAttribute('href', /^\/projects\/harbor-cafe\/runs\/[0-9a-f-]{36}$/);
  await expect(reasons.nth(1).getByRole('link')).toHaveCount(0);
  await expect(blog.getByText('Written in en.')).toBeVisible();
  expect(await names('The 12 best booking apps for salons')).toEqual(['Read again', 'Shortlist', 'Skip']);
  // A bare site stands for the whole site, and is read as one.
  await expect(rowOf(page, 'salon-weekly.example').getByText('Whole site')).toBeVisible();
  expect(await names('salon-weekly.example')).toEqual(['Read the site', 'Shortlist', 'Skip']);

  await blog.getByRole('button', { name: 'Shortlist' }).click();
  await expect(panel.getByText('Shortlisted The 12 best booking apps for salons. It is under Shortlisted now.')).toBeVisible();
  await panel.getByLabel('Show').selectOption('shortlisted');
  // The line about the move goes with the next choice of a filter.
  await expect(panel.getByText(/It is under Shortlisted now\./)).toHaveCount(0);
  await expect(panel.getByText(/1–2 of 2/)).toBeVisible();
  expect(await names('The 12 best booking apps for salons')).toEqual(['Read again', 'Skip', 'Reopen']);
  await panel.getByLabel('Show').selectOption('skipped');
  await expect(panel.getByText('Skipped: Only lists coupons')).toBeVisible();
  expect(await names('coupons.example.org')).toEqual(['Read the page', 'Reopen']);

  await panel.getByLabel('Show').selectOption('open');
  await panel.getByLabel('Found because').selectOption('link-gap');
  await expect(panel.getByText(/1–2 of 2/)).toBeVisible();
  await noSeriousFinding(page);
});

test('skipping a prospect asks for a reason in place of the buttons', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  const row = rowOf(page, 'Salon tools worth paying for');
  await row.getByRole('button', { name: 'Skip' }).click();
  const reason = row.getByLabel('Why skip it');
  await expect(reason).toBeFocused();
  await expect(reason).toHaveAttribute('maxlength', '300');
  await expect(row.getByRole('button')).toHaveText(['Skip it', 'Cancel']);
  await row.getByRole('button', { name: 'Skip it' }).click();
  await expect(reason).toBeVisible();
  await row.getByRole('button', { name: 'Cancel' }).click();
  await expect(row.getByRole('button', { name: 'Skip' })).toBeFocused();
  await expect(row.getByRole('button', { name: 'Shortlist' })).toBeVisible();
});

test('while another page is read the old rows are gone, and a second press of Next goes no further', async ({ page, openAs }) => {
  await openAs('mentions-many', mentions);
  const panel = panelOf(page);
  await expect(panel.getByText(/1–20 of 45/)).toBeVisible();
  let letGo = () => {};
  const held = new Promise<void>((done) => {
    letGo = done;
  });
  await page.route(/\/harbor-cafe\/prospects\?/, async (route) => {
    await held;
    await route.continue();
  });
  const next = panel.getByRole('button', { name: 'Next' });
  for (let press = 0; press < 3; press += 1) await next.press('Enter');
  await expect(panel.getByText('Loading prospects…')).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Shortlist' })).toHaveCount(0);
  await expect(next).toBeFocused();
  letGo();
  await expect(panel.getByText(/21–40 of 45/)).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Shortlist' })).toHaveCount(20);
});

test('the list of prospects turns its pages, and a filter starts it over', async ({ page, openAs }) => {
  await openAs('mentions-many', mentions);
  const panel = panelOf(page);
  await expect(panel.getByText(/1–20 of 45/)).toBeVisible();
  await panel.getByRole('button', { name: 'Next' }).click();
  await expect(panel.getByText(/21–40 of 45/)).toBeVisible();
  await panel.getByLabel('Found because').selectOption('cited');
  await expect(panel.getByText(/1–20 of 45/)).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Previous' })).toBeDisabled();
});

test('an import keeps the refused lines in the box, and sends no empty note', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  const panel = panelOf(page);
  await panel.getByText('Import addresses').click();
  const box = panel.getByLabel(/^Page addresses or sites, one per line/);
  const send = panel.getByRole('button', { name: 'Import', exact: true });
  await send.click();
  await expect(panel.getByRole('alert')).toHaveText('Paste at least one address.');
  await box.fill(Array.from({ length: 203 }, (_line, place) => `site-${place}.example`).join('\n'));
  await expect(panel.getByText(/203 of 200/)).toBeVisible();
  await send.click();
  await expect(panel.getByRole('alert')).toHaveText('Import 200 addresses at most at a time: remove 3.');

  await box.fill('example.org\nnot an address\nhttps://old.example.net/roundup');
  const sent = page.waitForRequest((request) => request.url().endsWith('/prospects/import'));
  await send.click();
  expect((await sent).postDataJSON()).toEqual({ addresses: ['example.org', 'not an address', 'https://old.example.net/roundup'] });
  await expect(panel.getByText(/Added 1 prospect\. 1 address was already a prospect\. Refused 1 line:/)).toBeVisible();
  await expect(box).toHaveValue('not an address');
  await expect(rowOf(page, 'example.org').getByText('Whole site')).toBeVisible();
});

test('a targeting changed elsewhere keeps the choices, and the next save takes them', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  const panel = panelOf(page);
  await panel.getByText('Targeting', { exact: true }).click();
  await expect(panel.getByRole('checkbox', { name: 'Leaves you out' })).toHaveCount(0);
  await expect(panel.getByRole('checkbox')).toHaveCount(4);
  const languages = panel.getByLabel('Languages to keep');
  await expect(languages).toHaveValue('en');
  const elsewhere = await page.request.put(targetingPath, { data: { revision: 1, skipReasons: [], languages: ['de'] } });
  expect(elsewhere.ok()).toBe(true);

  const save = panel.getByRole('button', { name: 'Save targeting' });
  await languages.fill('english');
  await save.click();
  await expect(panel.getByRole('alert')).toContainText(/"english" is not one/);
  await languages.fill('en fr');
  await panel.getByRole('checkbox', { name: 'Imported' }).check();
  await save.click();
  await expect(panel.getByText('Someone changed the targeting since you opened it. Save again to keep these choices.')).toBeVisible();
  await expect(panel.getByRole('alert')).toHaveCount(0);
  await expect(languages).toHaveValue('en fr');
  await save.click();
  await expect(panel.getByText('Targeting saved.')).toBeVisible();
  const saved = await (await page.request.get(targetingPath)).json();
  expect([saved.revision, saved.skipReasons, saved.languages]).toEqual([3, ['link-gap', 'imported'], ['en', 'fr']]);

  // The next search skips the open prospects found only for a reason that is left out.
  await panel.getByRole('button', { name: 'Find prospects' }).click();
  await expect(panel.getByText('Skipped 2 open prospects your targeting leaves out.', { exact: false })).toBeVisible();
});

test('a blocked site needs an address, and says how many prospects it skipped', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  const panel = panelOf(page);
  await panel.getByText('Targeting', { exact: true }).click();
  const block = panel.getByRole('button', { name: 'Block', exact: true });
  await expect(block).toBeDisabled();
  await panel.getByLabel('Sites never to approach, one per line').fill('https://www.example.org/about');
  await block.click();
  await expect(panel.getByText('Skipped 1 prospect on the blocked sites.')).toBeVisible();
  await expect(panel.getByLabel('Sites never to approach, one per line')).toHaveValue('');
  await expect(panel.getByRole('button', { name: 'Unblock example.org', exact: true })).toBeVisible();
  await expect(rowOf(page, 'The 12 best booking apps for salons')).toHaveCount(0);
});
