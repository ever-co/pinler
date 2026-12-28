// SPDX-License-Identifier: Apache-2.0
import { readFileSync } from 'node:fs';
import { addresses, keys, expect, test } from '../frame/index.ts';

const api = `${addresses.api}/v1`;
// The stand-in serves this article and its site's contact page.
const article = 'https://reviews.example.org/salon-guides/best-booking-apps';
const title = 'The 9 best salon booking apps';
const optOut = 'If you would rather not hear from me about this, reply and I will not write again.';

test('drafts a pitch from a shortlisted page, checks it, and hands the approved text over to send', async ({ page }) => {
  test.setTimeout(120_000);
  const token = keys.mentions;
  const headers = { authorization: 'Bearer ' + token };
  const created = await page.request.post(api + '/projects', { headers,
    data: { name: 'Slotwise', domain: 'slotwise.example.com' } });
  expect(created.ok()).toBe(true);
  const project = (await created.json()).id;

  await page.goto('/projects/' + project + '/mentions');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const prospects = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Prospects', exact: true }) });
  const pitches = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Pitches', exact: true }) });
  await expect(pitches.getByText('No pitches yet')).toBeVisible();
  await expect(pitches.getByText('No prospect is shortlisted.', { exact: false })).toBeVisible();

  await prospects.locator('summary', { hasText: 'Import addresses' }).click();
  await prospects.getByLabel(/^Page addresses or sites, one per line/).fill(article);
  await prospects.getByRole('button', { name: 'Import', exact: true }).click();
  await expect(prospects.getByText('Added 1 prospect.')).toBeVisible();
  const row = prospects.locator('li', { has: page.locator('a[href="' + article + '"]') }).first();
  await row.getByRole('button', { name: 'Read the page' }).click();
  await expect(row.getByText('Does not name or link your product.')).toBeVisible();
  await row.getByRole('button', { name: 'Shortlist' }).click();
  await expect(prospects.getByText('Shortlisted ' + title + '. It is under Shortlisted now.')).toBeVisible();

  await pitches.locator('summary', { hasText: 'Sender' }).click();
  await expect(pitches.getByLabel('Opt-out line (optional)')).toHaveValue(optOut);
  await pitches.getByLabel('Your name').fill('Marie Laurent');
  await pitches.getByLabel('Company (optional)').fill('Slotwise');
  await pitches.getByLabel('Postal address (optional)').fill('1 Example Street, Springfield');
  await pitches.getByRole('button', { name: 'Save the sender' }).click();
  await expect(pitches.getByText('Saved.', { exact: true })).toBeVisible();

  await pitches.locator('summary', { hasText: 'Follow-ups' }).click();
  await expect(pitches.getByLabel('Days without an answer')).toHaveValue('5');
  await expect(pitches.getByLabel('Follow-ups per thread')).toHaveValue('2');
  await pitches.getByLabel('Days without an answer').fill('7');
  await pitches.getByRole('button', { name: 'Save the follow-ups' }).click();
  await expect(pitches.getByText('Saved. A follow-up comes due after 7 days without an answer, at most 2 per thread.'))
    .toBeVisible();

  await expect(pitches.getByLabel('Shortlisted prospect')).toContainText(title);
  await pitches.getByRole('button', { name: 'Prepare a pitch' }).click();
  await expect(pitches.getByText(/^1–1 of 1$/)).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Close the pitch for ' + title })).toBeVisible();
  await expect(pitches.getByText('To fix: Write a subject line.')).toBeVisible();
  const approve = pitches.getByRole('button', { name: 'Approve the pitch' });
  await expect(approve).toBeDisabled();
  await expect(pitches.getByText('Fix the 3 checks marked to fix, then approve.')).toBeVisible();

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
  await pitches.getByLabel(/^Subject/).fill('A tenth app for your list');
  await pitches.getByLabel(/^Message/).fill('Hi Dana,\n\nYou wrote "we tested every app with a big team" and '
    + 'Slotwise was built for small salons: https://slotwise.example.com/\n\nWould you add it to the list?');
  await expect(approve).toBeDisabled();
  await expect(pitches.getByText('Save to check your edits.')).toBeVisible();
  await pitches.getByRole('button', { name: 'Save the pitch' }).click();
  await expect(pitches.getByText('To fix: This quote is not on the page', { exact: false })).toBeVisible();
  await expect(approve).toBeDisabled();

  await pitches.getByLabel(/^Message/).fill('Hi Dana,\n\nYou wrote "We tested each app with a small salon team" and '
    + 'Slotwise was built for that team: https://slotwise.example.com/\n\nWould you add it to the list?');
  await pitches.getByRole('button', { name: 'Save the pitch' }).click();
  await expect(pitches.getByText('All checks pass.')).toBeVisible();
  await expect(pitches.getByText('Version 4, written by you', { exact: false })).toBeVisible();
  const writing = pitches.getByText('Pinler can also write it for you', { exact: false });
  await expect(writing).toBeVisible();
  await approve.click();

  await expect(pitches.getByRole('heading', { name: 'Send it yourself' })).toBeVisible();
  await expect(writing).toHaveCount(0);
  await expect(pitches.getByLabel(/^Show/)).toHaveValue('approved');
  const mailApp = pitches.getByRole('link', { name: 'Open in mail app' });
  await expect(mailApp).toHaveAttribute('href', /^mailto:editor@reviews\.example\.org\?subject=A%20tenth%20app/);
  await expect(pitches.getByText('Marie Laurent, Slotwise', { exact: false }).last()).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Copy text' })).toBeVisible();
  await expect(pitches.getByLabel('How you sent it')).toHaveValue('mail-app');
  await pitches.getByLabel('Note (optional)').fill('From my work address');
  await pitches.getByRole('button', { name: 'Mark as sent' }).click();
  await expect(pitches.getByText('Marked the pitch for ' + title + ' as sent. It is under Sent now.')).toBeVisible();

  await pitches.getByLabel(/^Show/).selectOption('sent');
  await expect(pitches.locator('span', { hasText: /^Waiting for an answer$/ })).toBeVisible();
  await pitches.getByRole('button', { name: 'Open the pitch for ' + title }).click();
  await expect(pitches.getByText(/^Sent .+, from my mail app\. From my work address$/)).toBeVisible();
  await expect(pitches.getByText('editor@reviews.example.org', { exact: true })).toBeVisible();

  await expect(pitches.getByRole('heading', { name: 'Thread' })).toBeVisible();
  await expect(pitches.getByText(/^Waiting for their answer\. A follow-up is due on [A-Z][a-z]{2} \d{1,2}, \d{4}\.$/)).toBeVisible();
  const reply = 'Happy to list it for a $50 fee.';
  await pitches.getByLabel('Paste their reply').fill(reply);
  await pitches.getByRole('button', { name: 'Add their reply' }).click();
  await expect(pitches.getByText(reply, { exact: true })).toBeVisible();
  await expect(pitches.getByText(/^Their reply, received /)).toBeVisible();
  await expect(pitches.getByText('They asked for something only you can decide. Answer them from your mail app.')).toBeVisible();
  await expect(pitches.locator('span', { hasText: /^Needs you$/ })).toBeVisible();
  await expect(pitches.getByText(/^It names a price or a fee/)).toBeVisible();
  await expect(pitches.getByLabel('Paste their reply')).toHaveValue('');

  await pitches.getByRole('combobox', { name: 'State', exact: true }).selectOption('agreed');
  await pitches.getByRole('button', { name: 'Save the state' }).click();
  await expect(pitches.getByText('They agreed. There is nothing more to send.')).toBeVisible();
  await expect(pitches.getByText(/^It names a price or a fee/)).toHaveCount(0);
  await expect(pitches.getByRole('button', { name: 'Save the state' })).toBeDisabled();
  await pitches.getByLabel('Page with the mention').fill(article);
  await pitches.getByRole('button', { name: 'Save the page' }).click();
  await expect(pitches.getByRole('link', { name: article })).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Save the page' })).toBeDisabled();
  await pitches.getByRole('button', { name: 'Check the page' }).click();
  await expect(pitches.getByText('This project has no product profile yet.')).toBeVisible();
  const profiled = await page.request.put(api + '/projects/' + project + '/profile', { headers,
    data: { name: 'Slotwise', kind: 'saas', summary: 'Salon booking.', description: 'Online booking for salons.',
      pricing: 'paid', openSource: false, categories: [] } });
  expect(profiled.ok()).toBe(true);
  await pitches.getByRole('button', { name: 'Check the page' }).click();
  await expect(pitches.getByText('The page does not mention Slotwise.')).toBeVisible();
  await expect(pitches.getByText('They agreed. There is nothing more to send.')).toBeVisible();
  const download = page.waitForEvent('download');
  await pitches.getByRole('button', { name: 'Download outreach CSV' }).click();
  const report = await download;
  expect(report.suggestedFilename()).toMatch(/^outreach-report-.+\.csv$/);
  const lines = readFileSync(await report.path(), 'utf8').trim().split(/\r\n/);
  expect(lines).toHaveLength(2);
  expect(lines[1]).toContain('"agreed"');
  expect(lines[1]).toContain('"' + article + '"');
  expect(lines[1]).toContain('"The page does not mention Slotwise."');
  const printed = await page.context().newPage();
  await printed.goto(await pitches.getByRole('link', { name: 'Print report' }).getAttribute('href'));
  await expect(printed.getByRole('heading', { level: 1, name: /outreach report$/i })).toBeVisible();
  await expect(printed.getByRole('table', { name: 'Outreach threads' }).getByRole('cell', { name: 'Agreed' })).toBeVisible();
  await expect(printed.getByRole('link', { name: article })).toBeVisible();
  await expect(printed.getByText('The page does not mention Slotwise.')).toBeVisible();
  await printed.close();

  await pitches.getByRole('combobox', { name: 'State', exact: true }).selectOption('replied');
  await pitches.getByRole('button', { name: 'Save the state' }).click();
  await expect(pitches.getByText('They answered.', { exact: true })).toBeVisible();
  await pitches.getByRole('button', { name: 'Draft an answer' }).click();
  await expect(pitches.getByLabel(/^Show/)).toHaveValue('draft');
  await expect(pitches.getByRole('textbox', { name: 'Subject' })).toHaveValue('Re: A tenth app for your list');

  await pitches.getByLabel(/^Show/).selectOption('sent');
  await pitches.getByRole('button', { name: 'Open the pitch for ' + title }).click();
  await pitches.getByLabel('They gave another address').fill('news@reviews.example.org');
  await pitches.getByRole('button', { name: 'Open a pitch to this address' }).click();
  await expect(pitches.getByText('Finish the open message to this prospect first: send it, or skip it.')).toBeVisible();
});
