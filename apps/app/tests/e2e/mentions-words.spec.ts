// SPDX-License-Identifier: Apache-2.0
// The sentences of the section "Mentions" that no walk through it needs: what each part is for, what stands in an empty
// one, how a field wants to be filled, and what the page says while the server still reads.
import type { Locator, Page } from '@playwright/test';
import { expect, test } from './browser.ts';

const mentions = '/projects/harbor-cafe/mentions';
const api = '/api/v1/projects/harbor-cafe';

const panelOf = (page: Page, name: string) => page.getByRole('region', { name, exact: true });

async function says(part: Locator | Page, sentences: readonly string[]) {
  for (const sentence of sentences) await expect(part.getByText(sentence, { exact: true })).toBeVisible();
}

async function open(page: Page, state: string, name: string) {
  const pitches = panelOf(page, 'Pitches');
  await pitches.getByLabel('Show', { exact: true }).selectOption(state);
  await pitches.getByRole('button', { name: `Open the pitch for ${name}`, exact: true }).click();
  return pitches;
}

/** Keeps the answers of these addresses back until the returned function is called. */
async function heldBack(page: Page, address: RegExp) {
  let letGo = () => {};
  const held = new Promise<void>((done) => {
    letGo = done;
  });
  await page.route(address, async (route) => {
    await held;
    await route.continue();
  });
  return letGo;
}

test('a project without anything yet reads what each part is for, and what to do first', async ({ page, openAs }) => {
  await openAs('mentions', mentions);
  const questions = panelOf(page, 'Buyer questions');
  await says(questions, [
    'What a buyer asks an answer engine before they know your product. Pinler asks these questions on a schedule and keeps which pages the answers cite.',
    "Leave your product's name out: a question that names it shows whether engines remember you, not whether they find you.",
  ]);
  const list = questions.getByLabel(/^Questions, one per line/);
  await expect(list).toHaveAttribute('placeholder', 'Which salon booking app is best for a small team?');
  await says(panelOf(page, 'Pages answers cite'), [
    "The pages engines cite when they answer your project's questions, cited for the most questions first. Read a page to see whether it names you or your competitors.",
    'Pages show here once answers to your questions cite them. Schedule the buyer questions above, or import an answer you captured under New research.',
  ]);

  const prospects = panelOf(page, 'Prospects');
  await says(prospects, [
    'Pages and sites worth asking to mention you: other sites answers cite, pages that name competitors and not you, sites that link to a competitor and not to you, and ranked lists you are missing from. Finding them costs nothing: Pinler looks through what the project already holds.',
    'Find prospects once answers cite other sites, or after a link gap or search result run. You can also import addresses you already have below.',
  ]);
  await prospects.getByText('Import addresses', { exact: true }).click();
  await says(prospects, ['A bare site such as example.org stands for the whole site.']);
  const addresses = prospects.getByLabel(/^Page addresses or sites, one per line/);
  await expect(addresses).toHaveAttribute('placeholder', 'https://blog.example.com/best-tools\nexample.org');
  await prospects.getByText('Targeting', { exact: true }).click();
  await says(prospects, [
    'Leave out prospects found only because they',
    'Leave the languages empty to keep every language. A page in another language, or one whose language Pinler does not know, cannot be shortlisted. The next search for prospects skips open ones found only for reasons you leave out.',
    'A blocked site covers its subdomains. Its open and shortlisted prospects are skipped.',
  ]);
  await expect(prospects.getByLabel('Languages to keep')).toHaveAttribute('placeholder', 'en, fr');

  const pitches = panelOf(page, 'Pitches');
  await says(pitches, [
    'A short e-mail to whoever runs a shortlisted page, asking for the mention. Pinler lists the contacts the page shows and checks every quote against the page. Nothing goes out until you approve the exact text and send it from your own mail app.',
    'New pitch',
    'No prospect is shortlisted. Shortlist a page under Prospects first: a pitch goes only to a page you chose.',
    'Prepare one above for a shortlisted prospect. Nothing leaves Pinler: you approve the text, then send it from your own mail app.',
  ]);
  await pitches.getByText('Sender', { exact: true }).click();
  await pitches.getByText('Follow-ups', { exact: true }).click();
  await says(pitches, [
    'These lines end every pitch. Some laws on commercial e-mail ask for a postal address and a way to stop hearing from you. Saving puts the new footer on every open pitch, which then needs approving again.',
    'A thread still waiting for an answer gets a follow-up once this many days passed since your last message. 0 follow-ups turns them off.',
  ]);
});

test('a saved list without questions says so, and a search without a new idea too', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  const list = { revision: 0, questions: [], competitors: ['rival.example'] };
  const saved = await page.request.put(`${api}/buyer-questions`, { data: list });
  expect(saved.ok()).toBe(true);
  await page.route(`**${api}/buyer-questions/suggestions`, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ response: answer, json: { ...(await answer.json()), suggestions: [] } });
  });
  await page.goto(mentions);
  const questions = panelOf(page, 'Buyer questions');
  await says(questions, ['No questions saved. Edit the list to add some.']);
  await questions.getByRole('button', { name: 'Edit questions' }).click();
  await questions.getByRole('button', { name: 'Suggest questions' }).click();
  await says(questions, ['No new questions to suggest. Every idea is already in the list.']);
});

test('the schedule says what a run can cost before the first preview', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  await says(panelOf(page, 'Ask them on a schedule'), [
    'Every scheduled run can cost money on this route. Preview the runs first: nothing is scheduled until you confirm.',
  ]);
  await expect(panelOf(page, 'Prospects').getByLabel('Found because').getByRole('option').first()).toHaveText('Any reason');
});

test('a draft says how to write it, where its contacts were found and what ends it', async ({ page, openAs }) => {
  await openAs('mentions-pitches', mentions);
  const pitches = await open(page, 'draft', 'The 9 best salon booking apps');
  await expect(pitches.getByLabel('Kind of request')).toHaveValue('add-to-list');
  await expect(pitches.getByLabel('Your page to propose')).toHaveValue('https://harbor-cafe.example.com/');
  await says(pitches, [
    'Quote the page word for word and link your page. Pinler adds the footer, and never a line saying how the pitch was written.',
    "Pinler has not looked for contacts yet. It reads the page and its site's contact page, nothing else.",
    'Pinler writes the subject and message from the page as read and your product profile, with the model on your own key. It spends tokens on that account and replaces the current subject and message.',
  ]);
  // The drafts ready for a batch, folded above, end with their footers too.
  await expect(pitches.getByText('Footer, from Sender', { exact: true }).last()).toBeVisible();
  await pitches.getByRole('button', { name: 'Find contacts' }).click();
  const contacts = pitches.getByRole('list', { name: 'Contacts the page shows' });
  await says(contacts, ['Shown as “Dana”', 'Shown as “Send us news”']);
  await expect(contacts.getByText('Shared mailbox').first()).toHaveAttribute('title', 'A team reads it, not one person.');
  await expect(contacts.getByText('Found on', { exact: false }).first()).toBeVisible();
  await pitches.getByRole('button', { name: 'Skip', exact: true }).click();
  await expect(pitches.getByLabel('Why skip it')).toHaveAttribute('placeholder', 'They stopped updating the list');

  await open(page, 'approved', 'Tools for a small salon');
  await expect(
    pitches.getByText('Pinler never sends a pitch: open it in your mail app or copy it, send it, then mark it as sent.', { exact: false }),
  ).toBeVisible();
  await open(page, 'sent', 'Salon magazine');
  await expect(pitches.getByText('The mention goes on', { exact: false })).toContainText('https://magazine.example.org/names-you.');
});

test('a draft whose page could not be read, and one without a sender, say what to do', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  await page.route(/\/harbor-cafe\/pitches\/[0-9a-f-]{36}$/, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ response: answer, json: { ...(await answer.json()), pageText: null, footer: '' } });
  });
  await page.goto(mentions);
  await says(await open(page, 'draft', 'The 9 best salon booking apps'), [
    'Pinler could not read the page when it prepared this pitch, so it cannot check quotes from it. Prepare it again under New pitch to read the page once more.',
    'No footer yet. Save the sender above: it says who the pitch is from.',
  ]);
});

test('the list for several pitches says what a tick approves, and which one has no address', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  const listed = await page.request.get(`${api}/pitches?state=draft&limit=20&offset=0`);
  const { pitches: drafts } = (await listed.json()) as { pitches: { id: string; revision: number; subject: string }[] };
  const written = drafts.find(({ subject }) => subject);
  const change = { revision: written?.revision, recipient: null };
  const changed = await page.request.patch(`${api}/pitches/${written?.id}`, { data: change });
  expect(changed.ok()).toBe(true);
  await page.goto(mentions);
  const pitches = panelOf(page, 'Pitches');
  await pitches.getByText('Approve several (2)').click();
  await says(pitches, [
    'Read each text and tick the ones you approve. Each is approved exactly as shown here; one that changed since stays a draft.',
    'To no address yet. Subject: A tenth app for your list',
  ]);
  await expect(pitches.getByRole('button', { name: 'Approve the pitches you tick' })).toBeDisabled();
});

test('each part says what it waits for while the server still reads', async ({ page, openAs }) => {
  test.slow();
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  const pitches = panelOf(page, 'Pitches');
  const firstReads = await heldBack(page, /\/v1\/providers$|state=shortlisted|\/outreach\/(?:targeting|sender|follow-up-settings)$/);
  await page.goto(mentions);
  await panelOf(page, 'Prospects').getByText('Targeting', { exact: true }).click();
  await pitches.getByText('Sender', { exact: true }).click();
  await pitches.getByText('Follow-ups', { exact: true }).click();
  await says(page, [
    'Loading answer routes…',
    'Loading shortlisted prospects…',
    'Loading targeting…',
    'Loading the sender…',
    'Loading the follow-up settings…',
  ]);
  firstReads();
  await expect(pitches.getByLabel('Follow-ups per thread')).toBeVisible();

  const draft = await heldBack(page, /\/harbor-cafe\/pitches\/[0-9a-f-]{36}$/);
  await open(page, 'draft', 'The 9 best salon booking apps');
  await says(pitches, ['Loading the pitch…']);
  const contacts = await heldBack(page, /\/contacts$/);
  draft();
  await says(pitches, ['Loading contacts…']);
  contacts();
  await expect(pitches.getByRole('button', { name: 'Find contacts' })).toBeVisible();

  const letters = await heldBack(page, /\/handoff$|\/outreach\/[0-9a-f-]{36}$/);
  await open(page, 'approved', 'Tools for a small salon');
  await says(pitches, ['Loading the approved text…']);
  await open(page, 'sent', 'The salon weekly');
  await says(pitches, ['Loading the text that went out…', 'Loading the thread…']);
  letters();
  await expect(pitches.getByText('Waiting for their answer. A follow-up is due.')).toBeVisible();
});

test('the report says what each column holds, and what it waits for', async ({ page, openAs }) => {
  await openAs('mentions-pitches', '/projects/harbor-cafe/overview');
  const report = await heldBack(page, /\/outreach\/report/);
  await page.goto('/print/outreach/harbor-cafe');
  await says(page, ['Loading the report…']);
  report();
  await expect(page.getByLabel('Threads by state')).toBeVisible();
  const table = page.getByRole('table', { name: 'Outreach threads' });
  for (const name of ['Page pitched', 'Sent to', 'Last reply']) await expect(table.getByRole('columnheader', { name, exact: true })).toBeVisible();
  await expect(table.getByRole('row', { name: /The salon weekly/ })).toContainText('No reply');
});
