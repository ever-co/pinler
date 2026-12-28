// SPDX-License-Identifier: Apache-2.0
// The content plan of a project: what its articles cover, the suggested headlines and the writing queue.
import type { Page } from '@playwright/test';
import { expect, test } from './browser.ts';

const content = '/projects/harbor-cafe/content';
const api = '/api/v1/projects/harbor-cafe/content';

const panelOf = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
const settingsOf = (page: Page) => panelOf(page, 'What the articles cover');
const suggestionsOf = (page: Page) => panelOf(page, 'Suggested headlines');
const queueOf = (page: Page) => panelOf(page, 'Writing queue');
const rowOf = (panel: ReturnType<typeof panelOf>, headline: string) =>
  panel.getByRole('listitem').filter({ has: panel.page().getByRole('heading', { name: headline, exact: true }) });
const headlinesOf = (panel: ReturnType<typeof panelOf>) => panel.getByRole('listitem').getByRole('heading');
const countOf = (page: Page, name: string) => page.getByLabel('Content plan').locator('div', { hasText: name }).locator('dd');

test('the section opens with the form, and the plan follows what is saved', async ({ page, openAs }) => {
  await openAs('key', content);
  const settings = settingsOf(page);
  await expect(settings.getByText(/^Say who the articles are for and what they cover\./)).toBeVisible();
  // Nothing was ever saved, so the form cannot be left.
  await expect(settings.getByRole('button', { name: 'Cancel' })).toHaveCount(0);
  await settings.getByLabel('Who the articles are for').fill('Owners of small salons.');
  await settings.getByLabel('Topics to cover').fill('bookings, , no-shows ');
  await settings.getByLabel('Competitors never to name').fill('Acme Booking');
  await settings.getByLabel('Articles to write').fill('1');
  await settings.getByLabel('Every').selectOption('Day');
  await settings.getByLabel('Sites whose links stay followed').fill('partner.example');
  await settings.getByRole('button', { name: 'Save settings' }).click();

  const facts = settings.locator('dl');
  await expect(facts.getByRole('term').first()).toHaveText('Readers');
  await expect(facts).toContainText('Owners of small salons.');
  await expect(facts).toContainText('bookings, no-shows');
  await expect(facts).toContainText('Nothing');
  await expect(facts).toContainText('Acme Booking');
  await expect(facts).toContainText('One article a day');
  await expect(facts).toContainText('You schedule each suggestion');
  await expect(facts).toContainText('Marked nofollow, except partner.example');
  await expect(queueOf(page).getByText('One article a day')).toBeVisible();
  const saved = await (await page.request.get(`${api}/settings`)).json();
  expect(saved).toMatchObject({ language: null, cover: ['bookings', 'no-shows'], paceCount: 1, pacePeriod: 'day', autopilot: false });
});

test('the settings are edited and left again, and the focus goes with the form', async ({ page, openAs }) => {
  await openAs('content', content);
  const settings = settingsOf(page);
  await settings.getByRole('button', { name: 'Edit settings' }).click();
  await expect(settings.getByLabel('Who the articles are for')).toBeFocused();
  await expect(settings.getByLabel('Topics to cover')).toHaveValue('bookings, no-shows, deposits');
  await settings.getByLabel('Topics to cover').fill('something else');
  await settings.getByRole('button', { name: 'Cancel' }).click();
  await expect(settings.getByRole('button', { name: 'Edit settings' })).toBeFocused();
  await expect(settings.locator('dl')).toContainText('bookings, no-shows, deposits');
});

test('a list with more than 50 entries is refused with a sentence, and nothing typed is lost', async ({ page, openAs }) => {
  await openAs('content', content);
  const settings = settingsOf(page);
  let saves = 0;
  page.on('request', (request) => {
    if (request.method() === 'PUT') saves += 1;
  });
  await settings.getByRole('button', { name: 'Edit settings' }).click();
  const topics = Array.from({ length: 53 }, (_topic, at) => `topic ${at + 1}`).join(', ');
  const cover = settings.getByLabel('Topics to cover');
  await cover.fill(topics);
  await settings.getByRole('button', { name: 'Save settings' }).click();
  await expect(settings.getByText('Keep 50 entries at most: remove 3.')).toBeVisible();
  await expect(cover).toBeFocused();
  await expect(cover).toHaveValue(topics);
  expect(saves).toBe(0);
});

test('a refusal of the server stays beside the form', async ({ page, openAs }) => {
  await openAs('content', content);
  const settings = settingsOf(page);
  await settings.getByRole('button', { name: 'Edit settings' }).click();
  await settings.getByLabel('Sites whose links stay followed').fill('partner');
  const autopilot = settings.getByLabel('Put new suggestions straight in the writing queue');
  const before = await autopilot.isChecked();
  await autopilot.setChecked(!before);
  await settings.getByRole('button', { name: 'Save settings' }).click();
  await expect(settings.getByRole('alert')).toHaveText('Give each site as a domain name, such as example.org.');
  await expect(settings.getByLabel('Sites whose links stay followed')).toHaveValue('partner');
  await expect(autopilot).toBeChecked({ checked: !before });
});

test('suggestions come from the research, and each is scheduled or declined', async ({ page, openAs }) => {
  await openAs('key', content);
  const suggestions = suggestionsOf(page);
  await expect(suggestions.getByRole('heading', { name: 'No suggestion waiting' })).toBeVisible();
  await suggestions.getByRole('button', { name: 'Suggest from research' }).click();
  await expect(suggestions.getByRole('status')).toHaveText('4 headlines added.');
  const facts = 'From "best salon booking apps": 1,200 searches a month, difficulty 20, rival.example ranks 3';
  await expect(rowOf(suggestions, 'Best salon booking apps')).toContainText(facts);
  await expect(countOf(page, 'Suggested')).toHaveText('4');

  await rowOf(suggestions, 'Best salon booking apps').getByRole('button', { name: 'Schedule' }).click();
  await expect(headlinesOf(queueOf(page))).toHaveText(['Best salon booking apps']);
  await rowOf(suggestions, 'Salon gift cards').getByRole('button', { name: 'Decline' }).click();
  await expect(headlinesOf(suggestions)).toHaveText(['Salon deposit policy', 'Acme Booking reviews']);
  await expect(countOf(page, 'Scheduled')).toHaveText('1');
  await expect(countOf(page, 'Declined')).toHaveText('1');
  await suggestions.getByRole('button', { name: 'Suggest from research' }).click();
  await expect(suggestions.getByRole('status')).toHaveText(/^Every researched query is already in the plan\./);
});

test('a project without research says what to run first, with the way there', async ({ page, openAs }) => {
  await openAs('key', '/projects/green-bikes/content');
  const suggestions = suggestionsOf(page);
  await suggestions.getByRole('button', { name: 'Suggest from research' }).click();
  await expect(suggestions.getByRole('alert')).toHaveText('Run keyword research or a keyword gap first. Suggestions come from its results.');
  await suggestions.getByRole('link', { name: 'Start keyword research' }).click();
  await expect(page).toHaveURL(/\/projects\/green-bikes\/research$/);
});

test('research that could not be read is no empty list of ideas', async ({ page, openAs }) => {
  const message = 'The keyword research of this project could not be read, so nothing was suggested. Try again later.';
  await page.route(`**${api}/suggestions`, (route) => route.fulfill({ status: 503, json: { status: 503, code: 'research_unread', message } }));
  await openAs('content', content);
  const suggestions = suggestionsOf(page);
  await suggestions.getByRole('button', { name: 'Suggest from research' }).click();
  await expect(suggestions.getByRole('alert')).toHaveText(message);
  await expect(suggestions.getByRole('link', { name: 'Start keyword research' })).toHaveCount(0);
  await expect(headlinesOf(suggestions)).toHaveCount(3);
});

test('the queue stands in its order, and a headline can go first', async ({ page, openAs }) => {
  await openAs('content', content);
  const queue = queueOf(page);
  const headlines = headlinesOf(queue);
  await expect(headlines).toHaveText(['What a missed visit costs a salon', 'How to cut no-shows at a salon', 'Deposit policies clients accept']);
  const first = rowOf(queue, 'What a missed visit costs a salon');
  await expect(first).toContainText(/\/what-a-missed-visit-costs-a-salon · Goes first/);
  await expect(first).toContainText('Reports on a story from Example News.');
  await expect(first.getByRole('link', { name: 'Read the story' })).toHaveAttribute('href', 'https://news.example.com/salon-fees');
  await expect(first.getByLabel('Position 1')).toBeVisible();

  await first.getByRole('button', { name: 'Write in turn' }).click();
  await expect(first).not.toContainText('Goes first');
  await rowOf(queue, 'How to cut no-shows at a salon').getByRole('button', { name: 'Write it first' }).click();
  await expect(headlines.first()).toHaveText('How to cut no-shows at a salon');
  await rowOf(queue, 'How to cut no-shows at a salon').getByRole('button', { name: 'Remove' }).click();
  await expect(headlines).toHaveCount(2);
  await expect(countOf(page, 'Declined')).toHaveText('2');
});

test('one headline is edited at a time, and a refused slug says why', async ({ page, openAs }) => {
  await openAs('content', content);
  const queue = queueOf(page);
  const row = rowOf(queue, 'How to cut no-shows at a salon');
  await rowOf(queue, 'What a missed visit costs a salon').getByRole('button', { name: 'Edit' }).click();
  await row.getByRole('button', { name: 'Edit' }).click();
  await expect(queue.getByLabel('Headline', { exact: true })).toHaveCount(1);
  await expect(row.getByLabel('Headline', { exact: true })).toBeFocused();
  await expect(row.getByLabel('Brief for the writer')).toHaveValue('Start with reminders.\nName two tools.');

  await row.getByLabel('Slug').fill('what-a-missed-visit-costs-a-salon');
  await row.getByRole('button', { name: 'Save headline' }).click();
  await expect(row.getByRole('alert')).toHaveText('Another open headline already uses this wording or slug.');
  await row.getByLabel('Slug').fill('cut-no-shows');
  await row.getByLabel('Brief for the writer').fill('');
  await row.getByRole('button', { name: 'Save headline' }).click();
  await expect(row).toContainText(/\/cut-no-shows/);
  await expect(row).not.toContainText('Start with reminders.');
  await expect(row.getByLabel('Slug')).toHaveCount(0);
  await expect(row.getByRole('button', { name: 'Edit' })).toBeFocused();
});

test('a headline that is being written has no buttons, and the page looks again until it is done', async ({ page, openAs }) => {
  await openAs('content', content);
  const queue = queueOf(page);
  const row = rowOf(queue, 'Deposit policies clients accept');
  await expect(row).toContainText(/\/deposit-policies-clients-accept · Being written/);
  await expect(row.getByRole('button')).toHaveCount(0);
  let reads = 0;
  page.on('request', (request) => {
    if (request.url().includes('/content/queue')) reads += 1;
  });
  await page.request.post('/stand-in/written', { data: { project: 'harbor-cafe' } });
  await expect(row).toHaveCount(0);
  await expect(countOf(page, 'Written')).toHaveText('4');
  // The draft it left stands under the articles, without a word from the person.
  await expect(headlinesOf(panelOf(page, 'Articles')).first()).toHaveText('Deposit policies clients accept');
  const readsWhenDone = reads;
  await page.waitForTimeout(4000);
  expect(reads).toBe(readsWhenDone);
});

const pasted = (count: number) => Array.from({ length: count }, (_line, at) => `Salon guide number ${at + 1}`);

test('230 pasted headlines give 230 answers', async ({ page, openAs }) => {
  await openAs('content', content);
  const sent: number[] = [];
  page.on('request', (request) => {
    if (request.method() === 'POST' && request.url().endsWith('/content/headlines')) sent.push(request.postDataJSON().headlines.length);
  });
  const queue = queueOf(page);
  await queue.getByText('Add your own headlines').click();
  const lines = pasted(230);
  lines[104] = 'Acme Booking for beginners';
  await queue.getByLabel('One headline per line').fill(lines.join('\n'));
  await queue.getByRole('button', { name: 'Add to the queue' }).click();
  await expect(queue.getByText('Skipped "Acme Booking for beginners". The settings exclude "Acme Booking".')).toBeVisible();
  await expect(queue.getByLabel('One headline per line')).toHaveValue('');
  expect(sent).toEqual([100, 100, 30]);
  // Two waited before, and one of the pasted ones was skipped.
  await expect(countOf(page, 'Scheduled')).toHaveText('231');
});

test('headlines that could not be added stay in the field', async ({ page, openAs }) => {
  const message = 'The server is busy. Try again in a minute.';
  const field = queueOf(page).getByLabel('One headline per line');
  const takesWords: boolean[] = [];
  await page.route(`**${api}/headlines`, async (route) => {
    takesWords.push(await field.isEditable());
    if (takesWords.length === 2) await route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message } });
    else await route.continue();
  });
  await openAs('content', content);
  const queue = queueOf(page);
  await queue.getByText('Add your own headlines').click();
  await field.fill(pasted(130).join('\n'));
  await queue.getByRole('button', { name: 'Add to the queue' }).click();
  await expect(queue.getByRole('alert')).toHaveText(message);
  await expect(field).toHaveValue(pasted(130).slice(100).join('\n'));
  await expect(field).toBeEditable();
  // What a person would type while headlines are on their way would be lost.
  expect(takesWords).toEqual([false, false]);
  await expect(countOf(page, 'Scheduled')).toHaveText('102');
});

test('a viewer reads the plan and gets nothing that changes it', async ({ page, openAs }) => {
  await openAs('content-viewer', content);
  await expect(headlinesOf(suggestionsOf(page))).toHaveCount(3);
  const main = page.getByRole('main');
  await expect(main.getByText('You can read this workspace but not change it.')).toHaveCount(1);
  await expect(main.getByText('Readers', { exact: true })).toBeVisible();
  await expect(main.getByRole('button', { name: /^(Schedule|Decline|Suggest|Edit|Remove|Write first|Add)/ })).toHaveCount(0);
  await expect(main.locator('form')).toHaveCount(0);
});
