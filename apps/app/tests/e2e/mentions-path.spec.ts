// SPDX-License-Identifier: Apache-2.0
// The whole way of a mention in one walk: a question a buyer asks, the page an answer cites, the prospect, the pitch a
// person approves and sends, the reply, and the page that names the product. Its video shows the section at work.
import type { Page } from '@playwright/test';
import { expect, test } from './browser.ts';

const mentions = '/projects/harbor-cafe/mentions';
const question = 'Which salon booking app is best?';
const article = 'https://reviews.example.org/salon-guides/best-booking-apps';
const title = 'The 9 best salon booking apps';
const message =
  'Hi Dana,\n\nYou wrote "We tested each app with a small salon team" and Harbor Menu was built for that team: https://harbor-cafe.example.com/\n\nWould you add it to the list?';

const panelOf = (page: Page, name: string) => page.getByRole('region', { name, exact: true });

async function ask(page: Page) {
  const questions = panelOf(page, 'Buyer questions');
  await questions.getByLabel(/^Questions, one per line/).fill(question);
  await questions.getByLabel(/^Competitor sites, one per line/).fill('rival.example');
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('Read against rival.example.')).toBeVisible();
  const schedule = panelOf(page, 'Ask them on a schedule');
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await schedule.getByRole('button', { name: 'Schedule 1 question' }).click();
  await expect(schedule.getByText('Scheduled 1 question.', { exact: false })).toBeVisible();
}

async function shortlist(page: Page) {
  const cited = panelOf(page, 'Pages answers cite');
  const listed = cited.locator('li', { hasText: 'reviews.example.org' });
  await expect(listed.getByText('Cited once for 1 question', { exact: false })).toBeVisible();
  const prospects = panelOf(page, 'Prospects');
  await prospects.getByRole('button', { name: 'Find prospects' }).click();
  await expect(prospects.getByText('Found 1 new prospect.')).toBeVisible();
  const row = prospects.locator('li', { has: page.locator(`a[href="${article}"]`) }).first();
  await row.getByRole('button', { name: 'Read the page' }).click();
  await expect(row.getByText('Does not name or link your product.')).toBeVisible();
  await row.getByRole('button', { name: 'Shortlist' }).click();
  await expect(prospects.getByText('Shortlisted The 9 best salon booking apps. It is under Shortlisted now.')).toBeVisible();
}

async function write(page: Page) {
  const pitches = panelOf(page, 'Pitches');
  await pitches.getByText('Sender', { exact: true }).click();
  await pitches.getByLabel('Your name').fill('Marie Laurent');
  await pitches.getByLabel('Company (optional)').fill('Harbor Menu');
  await pitches.getByLabel('Postal address (optional)').fill('1 Example Street, Springfield');
  await pitches.getByRole('button', { name: 'Save the sender' }).click();
  await expect(pitches.getByText('Saved.', { exact: true })).toBeVisible();
  await pitches.getByRole('button', { name: 'Prepare a pitch' }).click();
  await pitches.getByRole('button', { name: 'Find contacts' }).click();
  await pitches.getByRole('button', { name: 'Send to this address: editor@reviews.example.org' }).click();
  await expect(pitches.getByText('The pitch goes here')).toBeVisible();
  await pitches.getByLabel('Greeting name').fill('Dana');
  await pitches.getByLabel('Subject', { exact: true }).fill('A tenth app for your list');
  await pitches.getByLabel('Message', { exact: true }).fill(message);
  await pitches.getByRole('button', { name: 'Save the pitch' }).click();
  await expect(pitches.getByText('All checks pass.')).toBeVisible();
}

async function send(page: Page) {
  const pitches = panelOf(page, 'Pitches');
  await pitches.getByRole('button', { name: 'Approve the pitch' }).click();
  await expect(pitches.getByRole('link', { name: 'Open in mail app' })).toBeVisible();
  await pitches.getByRole('button', { name: 'Mark as sent' }).click();
  await expect(pitches.getByText('Marked the pitch for The 9 best salon booking apps as sent. It is under Sent now.')).toBeVisible();
}

async function settle(page: Page) {
  const pitches = panelOf(page, 'Pitches');
  await pitches.getByLabel('Show', { exact: true }).selectOption('sent');
  await pitches.getByRole('button', { name: `Open the pitch for ${title}` }).click();
  await pitches.getByLabel('Paste their reply').fill('Good idea. I add it to the list this week.');
  await pitches.getByRole('button', { name: 'Add their reply' }).click();
  await expect(pitches.getByText('They answered.', { exact: true })).toBeVisible();
  await pitches.getByRole('combobox', { name: 'State', exact: true }).selectOption('agreed');
  await pitches.getByRole('button', { name: 'Save the state' }).click();
  await pitches.getByLabel('Page with the mention').fill('https://reviews.example.org/names-you');
  await pitches.getByRole('button', { name: 'Save the page' }).click();
  await pitches.getByRole('button', { name: 'Check the page' }).click();
  await expect(pitches.getByText('Their page carries the mention.')).toBeVisible();
}

test('from the first question to a page that names the product', async ({ page, openAs }) => {
  test.slow();
  await openAs('mentions', mentions);
  await ask(page);
  // The schedule asks later. Here its answer is recorded, as a run of it would leave it.
  const recorded = await page.request.post('/stand-in/answers', {
    data: { project: 'harbor-cafe', prompt: question, citations: [article, 'https://rival.example/pricing'] },
  });
  expect(recorded.ok()).toBe(true);
  await page.reload();
  await shortlist(page);
  await write(page);
  await send(page);
  await settle(page);
  await panelOf(page, 'Pitches').getByRole('link', { name: 'Print report' }).click();
  const line = page.getByRole('table', { name: 'Outreach threads' }).getByRole('row', { name: new RegExp(title) });
  await expect(line).toContainText('Live');
  await expect(line.getByRole('link', { name: 'https://reviews.example.org/names-you' })).toBeVisible();
});
