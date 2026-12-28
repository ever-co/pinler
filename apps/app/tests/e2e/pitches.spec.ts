// SPDX-License-Identifier: Apache-2.0
// The pitches of a project, from the first draft to the thread it opened. The first tests walk the steps of the old app;
// the article, its contacts and the replies are made up in the stand-in, and nothing is sent anywhere.
import { readFile } from 'node:fs/promises';
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const mentions = '/projects/harbor-cafe/mentions';
const api = '/api/v1/projects/harbor-cafe';
const article = 'https://reviews.example.org/salon-guides/best-booking-apps';
const title = 'The 9 best salon booking apps';
const written =
  'Hi Dana,\n\nYou wrote "We tested each app with a small salon team" and Harbor Menu was built for that team: https://harbor-cafe.example.com/\n\nWould you add it to the list?';

const marie = { name: 'Marie Laurent', company: 'Harbor Menu', postalAddress: '1 Example Street, Springfield' };

const panelOf = (page: Page) => page.getByRole('region', { name: 'Pitches', exact: true });
const show = (page: Page) => panelOf(page).getByLabel('Show', { exact: true });

async function call<Answer>(page: Page, method: string, path: string, data?: unknown): Promise<Answer> {
  const response = await page.request.fetch(api + path, { method, data });
  expect(response.ok(), `${method} ${path}`).toBe(true);
  return (await response.json()) as Answer;
}

interface Listed {
  prospects: { id: string; address: string }[];
}

interface Version {
  id: string;
  revision: number;
  contentHash: string;
}

interface Thread extends Version {
  prospect: { title: string | null };
}

async function open(page: Page, state: string, name: string) {
  const panel = panelOf(page);
  await show(page).selectOption(state);
  await panel.getByRole('button', { name: `Open the pitch for ${name}`, exact: true }).click();
  return panel;
}

test('drafts a pitch from a shortlisted page', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await call(page, 'PUT', '/outreach/sender', marie);
  await page.goto(mentions);
  const prospects = page.getByRole('region', { name: 'Prospects', exact: true });
  const pitches = panelOf(page);
  await expect(pitches.getByText('No pitches yet')).toBeVisible();
  await expect(pitches.getByText('No prospect is shortlisted.', { exact: false })).toBeVisible();

  await prospects.getByText('Import addresses', { exact: true }).click();
  await prospects.getByLabel(/^Page addresses or sites, one per line/).fill(article);
  await prospects.getByRole('button', { name: 'Import', exact: true }).click();
  await expect(prospects.getByText('Added 1 prospect.')).toBeVisible();
  const row = prospects.locator('li', { has: page.locator(`a[href="${article}"]`) }).first();
  await row.getByRole('button', { name: 'Read the page' }).click();
  await expect(row.getByText('Does not name or link your product.')).toBeVisible();
  await row.getByRole('button', { name: 'Shortlist' }).click();
  await expect(prospects.getByText('Shortlisted The 9 best salon booking apps. It is under Shortlisted now.')).toBeVisible();

  await expect(pitches.getByLabel('Shortlisted prospect')).toContainText(title);
  await pitches.getByRole('button', { name: 'Prepare a pitch' }).click();
  await expect(pitches.getByText(/1–1 of 1/)).toBeVisible();
  await expect(pitches.getByRole('button', { name: `Close the pitch for ${title}` })).toBeVisible();
  await expect(pitches.getByText('To fix: Write a subject line.')).toBeVisible();
  const approve = pitches.getByRole('button', { name: 'Approve the pitch' });
  await expect(approve).toBeDisabled();
  await expect(pitches.getByText('Fix the 3 checks marked to fix, then approve.')).toBeVisible();
});

test('keeps who signs the pitches, and when a follow-up is due', async ({ page, openAs }) => {
  await openAs('mentions', mentions);
  const pitches = panelOf(page);
  await pitches.getByText('Sender', { exact: true }).click();
  await expect(pitches.getByLabel('Opt-out line (optional)')).toHaveValue(/^If you would rather not hear from me/);
  await pitches.getByLabel('Your name').fill('Marie Laurent');
  await pitches.getByLabel('Company (optional)').fill('Harbor Menu');
  await pitches.getByLabel('Postal address (optional)').fill('1 Example Street, Springfield');
  await pitches.getByRole('button', { name: 'Save the sender' }).click();
  await expect(pitches.getByText('Saved.', { exact: true })).toBeVisible();

  await pitches.getByText('Follow-ups', { exact: true }).click();
  await expect(pitches.getByLabel('Days without an answer')).toHaveValue('5');
  await expect(pitches.getByLabel('Follow-ups per thread')).toHaveValue('2');
  await pitches.getByLabel('Days without an answer').fill('7');
  await pitches.getByRole('button', { name: 'Save the follow-ups' }).click();
  await expect(pitches.getByText('Saved. A follow-up comes due after 7 days without an answer, at most 2 per thread.')).toBeVisible();
});

async function shortlisted(page: Page, address: string) {
  await call(page, 'POST', '/prospects/import', { addresses: [address] });
  const { prospects } = await call<Listed>(page, 'GET', '/prospects?state=open&limit=20&offset=0');
  const prospect = prospects.find((one) => one.address === address)?.id;
  await call(page, 'POST', `/prospects/${prospect}/check`);
  await call(page, 'PATCH', `/prospects/${prospect}`, { state: 'shortlisted' });
  return prospect;
}

/** A draft without a text for the shortlisted article, as the first test leaves it. */
async function drafted(page: Page): Promise<Version> {
  const prospect = await shortlisted(page, article);
  await call(page, 'PUT', '/outreach/sender', marie);
  await call(page, 'PUT', '/outreach/follow-up-settings', { days: 7, limit: 2 });
  return await call<Version>(page, 'POST', '/pitches', { prospectId: prospect });
}

test('checks a pitch until nothing is left to fix', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await drafted(page);
  await page.goto(mentions);
  const pitches = await open(page, 'draft', title);
  const approve = pitches.getByRole('button', { name: 'Approve the pitch' });

  await pitches.getByRole('button', { name: 'Find contacts' }).click();
  const contacts = pitches.getByRole('list', { name: 'Contacts the page shows' });
  await expect(contacts.getByText('Dana Reyes')).toBeVisible();
  await expect(contacts.getByText('Shared mailbox')).toHaveCount(2);
  await expect(contacts.getByText('dana@reviews.example.org')).toBeVisible();
  await expect(contacts.getByRole('link', { name: /reviews\.example\.org\/contact/ }).first()).toBeVisible();
  await pitches.getByRole('button', { name: 'Send to this address: editor@reviews.example.org' }).click();
  await expect(pitches.getByLabel('Send to', { exact: true })).toHaveValue('editor@reviews.example.org');
  await expect(contacts.getByText('The pitch goes here')).toBeVisible();

  await pitches.getByLabel('Greeting name').fill('Dana');
  await pitches.getByLabel('Subject', { exact: true }).fill('A tenth app for your list');
  await pitches.getByLabel('Message', { exact: true }).fill(written.replace('each app with a small salon team', 'every app with a big team'));
  await expect(approve).toBeDisabled();
  await expect(pitches.getByText('Save to check your edits.')).toBeVisible();
  await pitches.getByRole('button', { name: 'Save the pitch' }).click();
  await expect(pitches.getByText('To fix: This quote is not on the page', { exact: false })).toBeVisible();
  await expect(approve).toBeDisabled();

  await pitches.getByLabel('Message', { exact: true }).fill(written);
  await pitches.getByRole('button', { name: 'Save the pitch' }).click();
  await expect(pitches.getByText('All checks pass.')).toBeVisible();
  await expect(pitches.getByText('Version 4, written by you', { exact: false })).toBeVisible();
  await expect(pitches.getByRole('heading', { name: 'Write it for me' })).toBeVisible();
  await expect(approve).toBeEnabled();
});

test('hands the approved text over to send, and opens its thread', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  const { id, revision } = await drafted(page);
  const text = { recipient: 'editor@reviews.example.org', recipientName: 'Dana', subject: 'A tenth app for your list', body: written };
  await call(page, 'PATCH', `/pitches/${id}`, { revision, ...text });
  await page.goto(mentions);
  const pitches = await open(page, 'draft', title);
  await expect(pitches.getByText('All checks pass.')).toBeVisible();
  await pitches.getByRole('button', { name: 'Approve the pitch' }).click();

  await expect(pitches.getByRole('heading', { name: 'Send it yourself' })).toBeVisible();
  await expect(pitches.getByRole('heading', { name: 'Write it for me' })).toHaveCount(0);
  await expect(show(page)).toHaveValue('approved');
  const mailApp = pitches.getByRole('link', { name: 'Open in mail app' });
  await expect(mailApp).toHaveAttribute('href', /^mailto:editor@reviews\.example\.org\?subject=A%20tenth%20app/);
  await expect(pitches.getByText(/Marie Laurent, Harbor Menu/).last()).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Copy text' })).toBeVisible();
  await expect(pitches.getByLabel('How you sent it')).toHaveValue('mail-app');
  await pitches.getByLabel('Note (optional)').fill('From my work address');
  await pitches.getByRole('button', { name: 'Mark as sent' }).click();
  await expect(pitches.getByText('Marked the pitch for The 9 best salon booking apps as sent. It is under Sent now.')).toBeVisible();

  await show(page).selectOption('sent');
  await expect(pitches.locator('span', { hasText: /^Waiting for an answer$/ })).toBeVisible();
  await pitches.getByRole('button', { name: `Open the pitch for ${title}` }).click();
  await expect(pitches.getByText(/^Sent .+, from my mail app\. From my work address$/)).toBeVisible();
  await expect(pitches.getByText('editor@reviews.example.org', { exact: true })).toBeVisible();
  await expect(pitches.getByRole('heading', { name: 'Thread' })).toBeVisible();
  await expect(pitches.getByText(/Waiting for their answer\. A follow-up is due on Dec 27, 2026\./)).toBeVisible();
});

test('a pitch to another page of a site says when the site was written to', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  const { id, revision } = await drafted(page);
  const text = { recipient: 'editor@reviews.example.org', subject: 'A tenth app for your list', body: written };
  const { contentHash } = await call<Version>(page, 'PATCH', `/pitches/${id}`, { revision, ...text });
  await call(page, 'POST', `/pitches/${id}/approve`, { contentHash });
  await call(page, 'POST', `/pitches/${id}/sent`, { contentHash, via: 'mail-app' });
  const guide = 'reviews.example.org/salon-guides/no-shows';
  const prospect = await shortlisted(page, `https://${guide}`);
  await call(page, 'POST', '/pitches', { prospectId: prospect });
  await page.goto(mentions);
  const pitches = await open(page, 'draft', guide);
  await expect(pitches.getByText('You wrote to this site on Dec 20, 2026.')).toBeVisible();
  await open(page, 'sent', title);
  await expect(pitches.getByText('You wrote to this site', { exact: false })).toHaveCount(0);
});

test('the list for several pitches says which site was written to', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  const guide = 'weekly.example.org/salon-guides/no-shows';
  const prospect = await shortlisted(page, `https://${guide}`);
  const { id, revision } = await call<Version>(page, 'POST', '/pitches', { prospectId: prospect });
  const body = 'Hi,\n\nHarbor Menu keeps a guide to this: https://harbor-cafe.example.com/\n\nWould you add it?';
  await call(page, 'PATCH', `/pitches/${id}`, { revision, recipient: 'editor@weekly.example.org', subject: 'A guide for your readers', body });
  await page.goto(mentions);
  const pitches = panelOf(page);
  await pitches.getByText('Approve several (3)').click();
  const entry = pitches.locator('li', { has: page.getByRole('checkbox', { name: `Approve the pitch for ${guide}` }) }).last();
  await expect(entry.getByText('You wrote to this site on Dec 10, 2026.')).toBeVisible();
  await expect(entry.getByText('To editor@weekly.example.org. Subject: A guide for your readers')).toBeVisible();
  await expect(pitches.getByText('You wrote to this site', { exact: false })).toHaveCount(1);
});

test('a reply that asks for money needs the person, who settles it', async ({ page, openAs }) => {
  await openAs('mentions-pitches', mentions);
  const pitches = await open(page, 'sent', 'The salon weekly');
  const reply = 'Happy to list it for a $50 fee.';
  await expect(pitches.getByText('Waiting for their answer. A follow-up is due.')).toBeVisible();
  await pitches.getByLabel('Paste their reply').fill(reply);
  await pitches.getByRole('button', { name: 'Add their reply' }).click();
  await expect(pitches.getByText(reply, { exact: true })).toBeVisible();
  await expect(pitches.getByText(/^Their reply, received /)).toBeVisible();
  await expect(pitches.getByText('They asked for something only you can decide. Answer them from your mail app.')).toBeVisible();
  await expect(pitches.locator('span', { hasText: /^Needs you$/ })).toHaveCount(2);
  await expect(pitches.getByText(/^It names a price or a fee/)).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Draft an answer' })).toHaveCount(0);
  await expect(pitches.getByLabel('Paste their reply')).toHaveValue('');

  const state = pitches.getByRole('combobox', { name: 'State', exact: true });
  await state.selectOption('agreed');
  await pitches.getByRole('button', { name: 'Save the state' }).click();
  await expect(pitches.getByText('They agreed. There is nothing more to send.')).toBeVisible();
  await expect(pitches.getByText(/^It names a price or a fee/)).toHaveCount(0);
  await expect(pitches.getByRole('button', { name: 'Save the state' })).toBeDisabled();
});

/** Puts the thread of a sent pitch into a state, as a person does under its replies. */
async function settle(page: Page, name: string, state: string) {
  const { threads } = await call<{ threads: Thread[] }>(page, 'GET', '/outreach?limit=20&offset=0');
  const thread = threads.find(({ prospect }) => prospect.title === name);
  await call(page, 'PATCH', `/outreach/${thread?.id}`, { revision: thread?.revision, state });
}

test('the page with the mention is checked until it names the product', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  await settle(page, 'The salon weekly', 'agreed');
  await page.goto(mentions);
  const pitches = await open(page, 'sent', 'The salon weekly');
  const placement = pitches.getByLabel('Page with the mention');
  await placement.fill(article);
  await pitches.getByRole('button', { name: 'Save the page' }).click();
  await expect(pitches.getByRole('link', { name: article })).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Save the page' })).toBeDisabled();
  await pitches.getByRole('button', { name: 'Check the page' }).click();
  await expect(pitches.getByText('The page does not mention Harbor Menu.')).toBeVisible();
  await expect(pitches.getByText('They agreed. There is nothing more to send.')).toBeVisible();
  await placement.fill('https://weekly.example.org/names-you');
  await pitches.getByRole('button', { name: 'Save the page' }).click();
  await expect(pitches.getByText('The page does not mention Harbor Menu.')).toHaveCount(0);
  await pitches.getByRole('button', { name: 'Check the page' }).click();
  await expect(pitches.getByText('Their page carries the mention.')).toBeVisible();
});

test('an answer to a reply is a draft of its own, and nothing else opens beside it', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  await settle(page, 'The salon weekly', 'agreed');
  await page.goto(mentions);
  const pitches = await open(page, 'sent', 'The salon weekly');
  const state = pitches.getByRole('combobox', { name: 'State', exact: true });
  await state.selectOption('replied');
  await pitches.getByRole('button', { name: 'Save the state' }).click();
  await expect(pitches.getByText('They answered.', { exact: true })).toBeVisible();
  await pitches.getByRole('button', { name: 'Draft an answer' }).click();
  await expect(show(page)).toHaveValue('draft');
  await expect(pitches.getByRole('button', { name: 'Close the pitch for The salon weekly' })).toBeFocused();
  await expect(pitches.getByRole('textbox', { name: 'Subject' })).toHaveValue('Re: A tenth app for your list');

  await open(page, 'sent', 'The salon weekly');
  await pitches.getByLabel('They gave another address').fill('news@weekly.example.org');
  await pitches.getByRole('button', { name: 'Open a pitch to this address' }).click();
  await expect(pitches.getByText('Finish the open message to this prospect first: send it, or skip it.')).toBeVisible();
});

test('a reply that names another address ends the thread with a pitch to it', async ({ page, openAs }) => {
  await openAs('mentions-pitches', mentions);
  const pitches = await open(page, 'sent', 'The booking directory');
  await pitches.getByLabel('They gave another address').fill('news@paid.example.org');
  await pitches.getByRole('button', { name: 'Open a pitch to this address' }).click();
  await expect(show(page)).toHaveValue('draft');
  await expect(pitches.getByLabel('Send to', { exact: true })).toHaveValue('news@paid.example.org');
  await open(page, 'sent', 'The booking directory');
  await expect(pitches.getByText('They pointed to another address, and a new pitch was opened for it.')).toBeVisible();
  await expect(pitches.getByRole('combobox', { name: 'State', exact: true })).toHaveCount(0);
});

test('approves several drafts at once, each exactly as shown', async ({ page, openAs }) => {
  test.slow();
  await openAs('mentions-pitches', mentions);
  const pitches = panelOf(page);
  await pitches.getByText('Approve several (2)').click();
  const approve = pitches.getByRole('button', { name: /^Approve (the pitches you tick|\d+ pitch)/ });
  await expect(approve).toBeDisabled();
  await expect(pitches.getByText('To editor@guides.example.net. Subject: A tenth app for your list')).toBeVisible();
  await expect(pitches.getByText(/^To fix:/)).toHaveCount(0);
  const boxes = pitches.getByRole('checkbox', { name: /^Approve the pitch for / });
  await boxes.nth(0).check();
  await boxes.nth(1).check();
  await expect(approve).toHaveText('Approve 2 pitches');

  // A new postal address rewrites both footers while the boxes stay ticked: the texts in view change, so neither is
  // approved by its new hash.
  await pitches.getByText('Sender', { exact: true }).click();
  await pitches.getByLabel('Postal address (optional)').fill('2 Example Street');
  await pitches.getByRole('button', { name: 'Save the sender' }).click();
  await expect(pitches.getByText('Saved. 4 open pitches got the new footer and need approving again.')).toBeVisible();
  // The approved pitch is a draft again too, and its box was never ticked.
  await expect(boxes).toHaveCount(3);
  await expect(pitches.getByText('This text changed after you ticked it. Untick it and read it again.')).toHaveCount(2);
  await approve.click();
  await expect(pitches.getByText(/^No pitch was approved\./)).toBeVisible();
  await expect(show(page)).toContainText(/Draft \(4\)/);

  // The second text changes on the server after the person read it again, so the batch leaves it as a draft.
  await boxes.nth(0).check();
  await boxes.nth(1).check();
  const { pitches: drafts } = await call<{ pitches: Version[] }>(page, 'GET', '/pitches?state=draft&limit=20&offset=0');
  const [, changed] = drafts;
  await call(page, 'PATCH', `/pitches/${changed?.id}`, { revision: changed?.revision, subject: 'Another subject' });
  await approve.click();
  await expect(pitches.getByText(/^Approved 1 pitch\. How to choose a booking app stays a draft: The pitch changed/)).toBeVisible();
  await expect(show(page)).toContainText(/Approved \(1\)/);
  await expect(show(page)).toContainText(/Draft \(3\)/);
});

test('prepares every due follow-up from the notice', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  const threads = page.waitForRequest((request) => new URL(request.url()).pathname === `${api}/outreach`);
  await page.goto(mentions);
  expect(new URL((await threads).url()).searchParams.get('limit')).toBe('200');
  const pitches = panelOf(page);
  await expect(pitches.getByText('1 follow-up is due.')).toBeVisible();
  await pitches.getByRole('button', { name: 'Show sent pitches' }).click();
  await expect(show(page)).toHaveValue('sent');
  await expect(pitches.getByText('1 follow-up is due.')).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Show sent pitches' })).toHaveCount(0);
  await expect(pitches.locator('span', { hasText: /^Follow-up due$/ })).toHaveCount(1);
  const posted: string[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith('/follow-up')) posted.push(new URL(request.url()).pathname);
  });
  await pitches.getByRole('button', { name: 'Prepare the follow-ups' }).click();
  await expect(pitches.getByText('Prepared 1 follow-up draft. Write it, then approve it.')).toBeVisible();
  await expect(show(page)).toHaveValue('draft');
  expect(posted).toEqual([expect.stringMatching(/\/outreach\/[0-9a-f-]{36}\/follow-up$/)]);
  await pitches.getByRole('button', { name: 'Open the pitch for The salon weekly' }).click();
  await expect(pitches.getByRole('textbox', { name: 'Subject' })).toHaveValue('Re: A tenth app for your list');
});

test('a connected model writes the pitch, and the person still has to approve it', async ({ page, openAs }) => {
  test.slow();
  await openAs('mentions-pitches', mentions);
  const pitches = await open(page, 'draft', title);
  await expect(pitches.getByLabel('Writing model')).toContainText('Made-up writer');
  // Unsaved words would be lost, so the model waits for the save.
  await pitches.getByLabel('Subject', { exact: true }).fill('Another subject');
  await expect(pitches.getByRole('button', { name: 'Write it for me' })).toBeDisabled();
  await pitches.getByLabel('Subject', { exact: true }).fill('A tenth app for your list');
  await pitches.getByRole('button', { name: 'Write it for me' }).click();
  await expect(pitches.getByRole('status').filter({ hasText: 'Made-up writer' })).toBeVisible();
  await expect(pitches.getByLabel('Message', { exact: true })).toBeDisabled();
  await expect(pitches.getByText('Made-up writer wrote this version. Read it before you approve it.')).toBeVisible({ timeout: 15_000 });
  await expect(pitches.getByLabel('Subject', { exact: true })).toHaveValue('One more app for your list');
  await expect(pitches.getByText(/^Version 4, written by Pinler/)).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Approve the pitch' })).toBeEnabled();
  await expect(show(page)).toHaveValue('draft');
});

test('without a writing model the pitch says where to connect one', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  const off = await page.request.patch('/api/v1/providers/made-up-writer/settings', { data: { enabled: false } });
  expect(off.ok()).toBe(true);
  await page.goto(mentions);
  const pitches = await open(page, 'draft', title);
  await expect(pitches.getByText('Pinler can also write it for you: connect a writing model with your own key.')).toBeVisible();
  const link = pitches.getByRole('link', { name: 'connect a writing model' });
  await expect(pitches.getByRole('button', { name: 'Write it for me' })).toHaveCount(0);
  await link.click();
  await expect(page).toHaveURL('/projects/harbor-cafe/providers#writing-models');
  await expect(page.locator('#writing-models')).toBeFocused();
});

test('a pitch changed elsewhere shows its latest version, and the edits have to be made again', async ({ page, openAs }) => {
  await openAs('mentions-pitches', mentions);
  const pitches = await open(page, 'draft', title);
  const subject = pitches.getByLabel('Subject', { exact: true });
  await subject.fill('My own subject');
  const { pitches: drafts } = await call<{ pitches: Version[] }>(page, 'GET', '/pitches?state=draft&limit=20&offset=0');
  await call(page, 'PATCH', `/pitches/${drafts[0]?.id}`, { revision: drafts[0]?.revision, subject: 'From somebody else' });
  await pitches.getByRole('button', { name: 'Save the pitch' }).click();
  await expect(
    pitches.getByText('Someone changed this pitch since you opened it. It shows the latest version now: make your edits again.'),
  ).toBeVisible();
  await expect(subject).toHaveValue('From somebody else');
  await subject.fill('My own subject');
  await pitches.getByRole('button', { name: 'Save the pitch' }).click();
  await expect(pitches.getByText(/^Version 5, written by you/)).toBeVisible();
  await expect(pitches.getByText('Someone changed this pitch', { exact: false })).toHaveCount(0);
});

test('an edit of an approved pitch drops the approval, and skipping it asks for a reason', async ({ page, openAs }) => {
  test.slow();
  const name = 'Tools for a small salon';
  await openAs('mentions-pitches', mentions);
  const pitches = await open(page, 'approved', name);
  await expect(pitches.getByRole('heading', { name: 'Send it yourself' })).toBeVisible();
  await pitches.getByRole('button', { name: 'Skip it instead' }).click();
  await expect(pitches.getByLabel('Why skip it')).toBeFocused();
  await pitches.getByRole('button', { name: 'Cancel' }).click();
  await expect(pitches.getByRole('button', { name: 'Skip it instead' })).toBeFocused();

  await pitches.getByLabel('Greeting name').fill('Sam');
  await expect(pitches.getByText('Saving a change drops the approval.')).toBeVisible();
  await pitches.getByRole('button', { name: 'Save the pitch' }).click();
  await expect(show(page)).toHaveValue('draft');
  await expect(pitches.getByRole('heading', { name: 'Send it yourself' })).toHaveCount(0);
  await expect(pitches.getByRole('button', { name: 'Approve the pitch' })).toBeVisible();

  await pitches.getByRole('button', { name: 'Skip', exact: true }).click();
  await pitches.getByLabel('Why skip it').fill('They closed the list');
  await pitches.getByRole('button', { name: 'Skip the pitch' }).click();
  await expect(pitches.getByText('Skipped the pitch for Tools for a small salon. It is under Skipped now.')).toBeVisible();
  await open(page, 'skipped', name);
  await expect(pitches.getByText('Skipped: They closed the list')).toBeVisible();
});

test('the list of pitches turns its pages, and another state starts it over', async ({ page, openAs }) => {
  test.slow();
  await openAs('mentions-many', '/projects/harbor-cafe/overview');
  const { prospects } = await call<Listed>(page, 'GET', '/prospects?state=open&limit=21&offset=0');
  for (const { id } of prospects) {
    await call(page, 'POST', `/prospects/${id}/check`);
    await call(page, 'PATCH', `/prospects/${id}`, { state: 'shortlisted' });
    await call(page, 'POST', '/pitches', { prospectId: id });
  }
  const choices = page.waitForRequest((request) => request.url().includes('/prospects?state=shortlisted'));
  await page.goto(mentions);
  expect(new URL((await choices).url()).searchParams.get('limit')).toBe('200');
  const pitches = panelOf(page);
  await expect(pitches.getByText(/1–20 of 21/)).toBeVisible();
  const pager = pitches.getByRole('navigation', { name: 'Pages of pitches' });
  await pager.getByRole('button', { name: 'Next' }).click();
  await expect(pitches.getByText(/21–21 of 21/)).toBeVisible();
  await show(page).selectOption('sent');
  await expect(pitches.getByText('No sent pitches.')).toBeVisible();
  await show(page).selectOption('draft');
  await expect(pitches.getByText(/1–20 of 21/)).toBeVisible();
});

test('the fields hold back what is too long', async ({ page, openAs }) => {
  await openAs('mentions-pitches', mentions);
  const pitches = panelOf(page);
  const holds = (label: string, limit: number) => expect(pitches.getByLabel(label, { exact: true })).toHaveAttribute('maxlength', String(limit));
  await pitches.getByText('Sender', { exact: true }).click();
  await holds('Your name', 120);
  await holds('Company (optional)', 120);
  await holds('Postal address (optional)', 300);
  await holds('Opt-out line (optional)', 300);
  await pitches.getByText('Follow-ups', { exact: true }).click();
  const days = pitches.getByLabel('Days without an answer');
  await expect(days).toHaveAttribute('min', '2');
  await expect(days).toHaveAttribute('max', '30');
  await expect(pitches.getByLabel('Follow-ups per thread')).toHaveAttribute('max', '2');
  await open(page, 'draft', title);
  await holds('Subject', 200);
  await holds('Message', 5000);
  await holds('Greeting name', 120);
  await pitches.getByRole('button', { name: 'Skip', exact: true }).click();
  await holds('Why skip it', 300);
  await open(page, 'approved', 'Tools for a small salon');
  await holds('Note (optional)', 300);
  await open(page, 'sent', 'The salon weekly');
  await holds('Paste their reply', 20_000);
});

test('the report lists every thread, on screen and in a file for spreadsheets', async ({ page, openAs }) => {
  await openAs('mentions-pitches', mentions);
  const pitches = panelOf(page);
  const saved = page.waitForEvent('download');
  await pitches.getByRole('button', { name: 'Download outreach CSV' }).click();
  const file = await saved;
  expect(file.suggestedFilename()).toBe('outreach-report-harbor-cafe.csv');
  const lines = (await readFile(await file.path(), 'utf8')).slice(1).trimEnd().split('\r\n');
  expect(lines).toHaveLength(4);
  expect(lines[0]).toMatch(/^"page","title","recipient","state","sent_at",/);
  expect(lines.find((line) => line.includes('"The booking directory"'))).toContain('"editor@paid.example.org","needs you"');

  await pitches.getByRole('link', { name: 'Print report' }).click();
  await expect(page).toHaveURL('/print/outreach/harbor-cafe');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Harbor Menu outreach report');
  await expect(page.getByText(/^3 threads · generated /)).toBeVisible();
  const table = page.getByRole('table', { name: 'Outreach threads' });
  await expect(table.getByRole('row')).toHaveCount(4);
  await expect(table.getByRole('row', { name: /Salon magazine/ })).toContainText('Live');
  await expect(table.getByRole('link', { name: 'https://magazine.example.org/names-you' })).toBeVisible();
  await noSeriousFinding(page);
  await page.getByRole('link', { name: 'Back to Mentions' }).click();
  await expect(page).toHaveURL(mentions);
});

test('a report left open reads the threads again when its tab comes back', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/print/outreach/harbor-cafe');
  const row = page.getByRole('table', { name: 'Outreach threads' }).getByRole('row', { name: /The booking directory/ });
  await expect(row).toContainText('Needs you');
  const listed = await page.request.get('/api/v1/projects/harbor-cafe/outreach?limit=100&offset=0');
  const { threads } = (await listed.json()) as { threads: { id: string; revision: number; state: string }[] };
  const asked = threads.find(({ state }) => state === 'needs-you');
  const change = { state: 'agreed', revision: asked?.revision };
  const agreed = await page.request.patch(`/api/v1/projects/harbor-cafe/outreach/${asked?.id}`, { data: change });
  expect(agreed.ok()).toBe(true);
  await page.evaluate(() => window.dispatchEvent(new Event('visibilitychange')));
  await expect(row).toContainText('Agreed');
});

test('a project without a thread has no report to offer', async ({ page, openAs }) => {
  await openAs('mentions', mentions);
  await expect(panelOf(page).getByText('No pitches yet')).toBeVisible();
  await expect(panelOf(page).getByRole('link', { name: 'Print report' })).toHaveCount(0);
  await page.goto('/print/outreach/harbor-cafe');
  await expect(page.getByText('No threads yet. Mark a pitch as sent under Pitches, then come back for the report.')).toBeVisible();
  await expect(page.getByRole('button', { name: /^Print/ })).toBeDisabled();
});
