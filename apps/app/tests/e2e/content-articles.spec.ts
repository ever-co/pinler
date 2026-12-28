// SPDX-License-Identifier: Apache-2.0
// The articles of a project: handing one in, its checks, its approval, a new version, and lists longer than a page.
import type { Page } from '@playwright/test';
import { expect, test } from './browser.ts';

const content = '/projects/harbor-cafe/content';
const api = '/api/v1/projects/harbor-cafe/content';

const panelOf = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
const queueOf = (page: Page) => panelOf(page, 'Writing queue');
const articlesOf = (page: Page) => panelOf(page, 'Articles');
const rowOf = (panel: ReturnType<typeof panelOf>, headline: string) =>
  panel.getByRole('listitem').filter({ has: panel.page().getByRole('heading', { name: headline, exact: true }) });
const headlinesOf = (panel: ReturnType<typeof panelOf>) => panel.getByRole('listitem').getByRole('heading');
const countOf = (page: Page, name: string) => page.getByLabel('Content plan').locator('div', { hasText: name }).locator('dd');

const hours = 'Opening hours that fill the chair';
const waitingList = 'A waiting list that fills gaps';
const reminders = 'Reminders clients answer';
const noShows = 'How to cut no-shows at a salon';

interface Listed {
  id: string;
  title: string;
  revision: number;
  contentHash: string;
}

/** The article as the server keeps it now. */
async function kept(page: Page, title: string): Promise<Listed> {
  const listed: Listed[] = await (await page.request.get(`${api}/articles`)).json();
  const found = listed.find((article) => article.title === title);
  if (!found) throw new Error(`There is no article "${title}".`);
  return found;
}

/** Somebody else saves a new version while the page stays open. */
async function savedByAnother(page: Page, title: string, markdown: string) {
  const { id, revision } = await kept(page, title);
  const answer = await page.request.patch(`${api}/articles/${id}`, { data: { revision, markdown } });
  expect(answer.status()).toBe(200);
}

/** Somebody else approves the newest version while the page stays open. */
async function approvedByAnother(page: Page, title: string) {
  const { id, contentHash } = await kept(page, title);
  const answer = await page.request.post(`${api}/articles/${id}/approve`, { data: { contentHash } });
  expect(answer.status()).toBe(200);
}

async function openArticle(page: Page, title: string) {
  const row = rowOf(articlesOf(page), title);
  await row.getByRole('button', { name: 'Open' }).click();
  await expect(row.getByText('Written by')).toBeVisible();
  return row;
}

/** Counts the calls that change something. */
function changesOf(page: Page) {
  const changes: string[] = [];
  page.on('request', (request) => {
    if (request.method() !== 'GET' && request.url().includes(api)) changes.push(request.method());
  });
  return changes;
}

test('an article handed in for a headline opens under the articles', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = rowOf(queueOf(page), noShows);
  await row.getByRole('button', { name: 'Add article' }).click();
  await expect(row.getByLabel('Title')).toBeFocused();
  await expect(row.getByLabel('Title')).toHaveValue(noShows);
  await expect(row.getByLabel('Slug')).toHaveValue('how-to-cut-no-shows-at-a-salon');
  await expect(row.getByText(/^Paste the article here, or ask your agent to write it/)).toBeVisible();
  await row.getByText('What the article must follow').click();
  await expect(row.getByText('Write a meta description of 70 to 160 characters.')).toBeVisible();
  await expect(row.getByText('Never name Acme Booking.')).toBeVisible();

  await row.getByLabel('Article in Markdown').fill('## Start with reminders\n\nSend one the day before.');
  await row.getByLabel('Sources').fill('https://news.example.com/no-shows\n\n https://partner.example/study ');
  await row.getByRole('button', { name: 'Save the draft' }).click();
  await expect(row).toHaveCount(0);
  const article = rowOf(articlesOf(page), noShows);
  await expect(article.getByRole('heading', { name: noShows })).toBeFocused();
  await expect(article).toContainText(/\/how-to-cut-no-shows-at-a-salon · 9 words · Draft · version 1/);
  await expect(article.getByText('To fix: Write a meta description. Search results show it under the title.')).toBeVisible();
  await expect(article.locator('dl')).toContainText('you');
  await expect(article.locator('dl')).toContainText('2');
  await expect(articlesOf(page).locator('.counter')).toHaveText('4');
  await expect(countOf(page, 'Written')).toHaveText('4');
});

test('a draft that is refused keeps every word', async ({ page, openAs }) => {
  await openAs('content', content);
  const changes = changesOf(page);
  const row = rowOf(queueOf(page), noShows);
  await row.getByRole('button', { name: 'Add article' }).click();
  await row.getByLabel('Slug').fill('reminders-clients-answer');
  await row.getByLabel('Meta description').fill('Short.');
  await expect(row.getByText('6 of 70 to 160 characters')).toBeVisible();
  await row.getByLabel('Article in Markdown').fill('Send a reminder.');
  const sources = Array.from({ length: 52 }, (_source, at) => `https://source-${at + 1}.example`).join('\n');
  await row.getByLabel('Sources').fill(sources);
  await row.getByRole('button', { name: 'Save the draft' }).click();
  await expect(row.getByText('Keep 50 sources at most: remove 2.')).toBeVisible();
  await expect(row.getByLabel('Sources')).toBeFocused();
  await expect(row.getByLabel('Sources')).toHaveValue(sources);
  expect(changes).toEqual([]);

  await row.getByLabel('Sources').fill('https://source-1.example');
  await row.getByRole('button', { name: 'Save the draft' }).click();
  await expect(row.getByRole('alert')).toHaveText('Another article already uses this slug.');
  await expect(row.getByLabel('Title')).toHaveValue(noShows);
  await expect(row.getByLabel('Slug')).toHaveValue('reminders-clients-answer');
  await expect(row.getByLabel('Meta description')).toHaveValue('Short.');
  await expect(row.getByLabel('Article in Markdown')).toHaveValue('Send a reminder.');
  await expect(row.getByLabel('Sources')).toHaveValue('https://source-1.example');
  await expect(headlinesOf(articlesOf(page))).toHaveCount(3);
});

test('one form of a headline is open at a time', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = rowOf(queueOf(page), noShows);
  await row.getByRole('button', { name: 'Edit' }).click();
  await row.getByRole('button', { name: 'Add article' }).click();
  await expect(row.getByLabel('Brief for the writer')).toHaveCount(0);
  await expect(row.getByLabel('Article in Markdown')).toBeVisible();
  await row.getByRole('button', { name: 'Edit' }).click();
  await expect(row.getByLabel('Article in Markdown')).toHaveCount(0);
  await expect(row.getByLabel('Brief for the writer')).toBeVisible();
});

test('a brief that cannot be read says so, and the article can still be written', async ({ page, openAs }) => {
  const message = 'The database did not answer. Try again in a minute.';
  await page.route(`**${api}/headlines/*/brief`, (route) => route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message } }));
  await openAs('content', content);
  const row = rowOf(queueOf(page), noShows);
  await row.getByRole('button', { name: 'Add article' }).click();
  await row.getByText('What the article must follow').click();
  await expect(row.getByRole('alert')).toHaveText(message);
  await expect(row.getByRole('button', { name: 'Save the draft' })).toBeEnabled();
});

test('an article shows what its checks found, its facts and its text', async ({ page, openAs }) => {
  await openAs('content', content);
  const articles = articlesOf(page);
  await expect(headlinesOf(articles)).toHaveText([hours, waitingList, reminders]);
  await expect(articles.locator('.counter')).toHaveText('3');
  await expect(rowOf(articles, hours)).toContainText(/words · Draft · version 2/);
  await expect(rowOf(articles, reminders)).toContainText(/words · Approved · version 1/);
  await expect(rowOf(articles, waitingList)).toContainText('2 to fix, 1 warning');

  const held = await openArticle(page, waitingList);
  await expect(held.getByText('To fix: Mentions "Acme Booking", which the content settings exclude.')).toBeVisible();
  await expect(held.getByText(/^Worth a look: The article has only \d+ words\.$/)).toBeVisible();
  await expect(held.locator('dl')).toContainText('Not written');
  await expect(held.locator('dl')).toContainText('your agent');
  await expect(held.locator('dl')).toContainText('None listed');
  await expect(held.getByRole('button', { name: 'Approve version 1' })).toBeDisabled();
  await expect(held.getByText('Fix the checks marked to fix, then approve.')).toBeVisible();
  await expect(held.getByRole('region', { name: 'Text of version 1' })).toContainText('## What to try first');
  await expect(held.getByRole('button', { name: 'Copy Markdown' })).toBeVisible();
  await expect(held.getByRole('button', { name: 'Copy structured data' })).toBeVisible();

  // One article is open at a time.
  await openArticle(page, hours);
  await expect(held.getByText('Written by')).toHaveCount(0);
  await rowOf(articles, hours).getByRole('button', { name: 'Close' }).click();
  await expect(articles.getByText('Written by')).toHaveCount(0);
});

test('an approval is for exactly the version on the screen', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  const { contentHash } = await kept(page, hours);
  const asked = page.waitForRequest((request) => request.url().endsWith('/approve'));
  await row.getByRole('button', { name: 'Approve version 2' }).click();
  expect((await asked).postDataJSON()).toEqual({ contentHash });
  await expect(row).toContainText(/words · Approved · version 2/);
  await expect(row.getByRole('button', { name: /^Approve version/ })).toHaveCount(0);
  await expect(row.getByRole('heading', { name: hours })).toBeFocused();
});

test('an article that changed meanwhile is not approved, and the new version shows', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  await savedByAnother(page, hours, 'Open on Monday evenings.');
  await row.getByRole('button', { name: 'Approve version 2' }).click();
  const refused = 'The article changed since you read it. Read it again and approve what you read.';
  await expect(row.getByRole('alert')).toHaveText(refused);
  await expect(row.getByRole('region', { name: 'Text of version 3' })).toHaveText('Open on Monday evenings.');
  await expect(row).toContainText(/Draft · version 3/);

  await row.getByRole('button', { name: 'Approve version 3' }).click();
  await expect(row).toContainText(/Approved · version 3/);
  await expect(row.getByRole('alert')).toHaveCount(0);
});

test('a check that holds an article today refuses its approval and shows', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  const settings = { cover: [], avoid: [], excludedCompetitors: ['Sheet of paper', 'Waiting list'], followedDomains: [] };
  await page.request.put(`${api}/settings`, { data: settings });
  await row.getByRole('button', { name: 'Approve version 2' }).click();
  const reason = 'Mentions "Waiting list", which the content settings exclude.';
  await expect(row.getByRole('alert')).toHaveText(`Fix these first: ${reason}`);
  await expect(row.getByText(`To fix: ${reason}`)).toBeVisible();
  await expect(row.getByRole('button', { name: 'Approve version 2' })).toBeDisabled();
});

test('who may not approve reads the sentence of the server', async ({ page, openAs }) => {
  const message = 'A person approves an article. Read it in Pinler and approve it there.';
  await page.route(`**${api}/articles/*/approve`, (route) => route.fulfill({ status: 403, json: { status: 403, code: 'needs_person', message } }));
  await openAs('content', content);
  const row = await openArticle(page, hours);
  await row.getByRole('button', { name: 'Approve version 2' }).click();
  await expect(row.getByRole('alert')).toHaveText(message);
  await expect(row).toContainText(/Draft · version 2/);
});

test('an approved article says before a save that it needs a new approval', async ({ page, openAs }) => {
  await openAs('content', content);
  const changes = changesOf(page);
  const row = await openArticle(page, reminders);
  await row.getByRole('button', { name: 'Edit' }).click();
  await expect(row.getByLabel('Title')).toBeFocused();
  const told = 'This version is approved. Saving a change makes a new version, which needs your approval again.';
  await expect(row.getByText(told)).toBeVisible();

  // Nothing changed, so nothing is saved and the approval stays.
  await row.getByRole('button', { name: 'Save a new version' }).click();
  await expect(row.getByLabel('Title')).toHaveCount(0);
  await expect(row.getByRole('button', { name: 'Edit' })).toBeFocused();
  expect(changes).toEqual([]);
  await expect(row).toContainText(/Approved · version 1/);

  await row.getByRole('button', { name: 'Edit' }).click();
  await row.getByLabel('Article in Markdown').fill('Ask one question in each reminder.');
  await row.getByRole('button', { name: 'Save a new version' }).click();
  await expect(row).toContainText(/6 words · Draft · version 2/);
  await expect(row.getByRole('button', { name: 'Approve version 2' })).toBeEnabled();
  await expect(row.getByRole('region', { name: 'Text of version 2' })).toHaveText('Ask one question in each reminder.');
});

test('while the editor is open, nothing can be approved', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  await row.getByRole('button', { name: 'Edit' }).click();
  await expect(row.getByRole('button', { name: /^Approve version/ })).toHaveCount(0);
  await row.getByRole('button', { name: 'Close the editor' }).click();
  await expect(row.getByRole('button', { name: 'Approve version 2' })).toBeVisible();
});

test('a version saved meanwhile is shown beside the words a person typed', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  await row.getByRole('button', { name: 'Edit' }).click();
  await row.getByLabel('Article in Markdown').fill('My own words.');
  await savedByAnother(page, hours, 'The words of a colleague.');
  await row.getByRole('button', { name: 'Save a new version' }).click();
  await expect(row.getByRole('alert')).toHaveText('The article changed since revision 2. Read it again.');
  await expect(row.getByLabel('Article in Markdown')).toHaveValue('My own words.');
  const below = 'Version 3 was saved while you were editing, and its text stands below. Save again to put yours in its place.';
  await expect(row.getByText(below)).toBeVisible();
  await expect(row.getByRole('region', { name: 'Text of version 3' })).toHaveText('The words of a colleague.');

  await row.getByRole('button', { name: 'Save a new version' }).click();
  await expect(row.getByRole('region', { name: 'Text of version 4' })).toHaveText('My own words.');
});

test('a version saved and approved meanwhile says that a save ends its approval', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  await row.getByRole('button', { name: 'Edit' }).click();
  await row.getByLabel('Article in Markdown').fill('My own words.');
  const approvalEnds = row.getByText('Saving a change makes a new version, which needs your approval again.');
  await expect(approvalEnds).toHaveCount(0);
  await savedByAnother(page, hours, 'The words of a colleague.');
  await approvedByAnother(page, hours);
  await row.getByRole('button', { name: 'Save a new version' }).click();
  await expect(row.getByText('Version 3 was saved while you were editing')).toBeVisible();
  await expect(approvalEnds).toBeVisible();
});

test('earlier versions say who wrote them and when', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  await row.getByText('Earlier versions').click();
  const versions = row.getByRole('listitem').filter({ hasText: /^Version/ });
  // The version on the page is not one of them, and the time has no seconds.
  await expect(versions).toHaveText([/^Version 1 by your agent, \d+ words, \w+ \d+, 2026, \d+:\d\d\s[AP]M\s*Bring version 1 back$/]);
  // The first version has none before it.
  const first = await openArticle(page, reminders);
  await expect(first.getByText('Earlier versions')).toHaveCount(0);
});

test('a version comes back with the approval its text had, and one nobody approved asks for it', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  await row.getByRole('button', { name: 'Approve version 2' }).click();
  await expect(row).toContainText(/Approved · version 2/);
  await row.getByText('Earlier versions').click();
  await expect(row.getByRole('button', { name: 'Bring version 2 back' })).toHaveCount(0);
  await row.getByRole('button', { name: 'Bring version 1 back' }).press('Enter');
  await expect(row).toContainText(/Draft · version 3/);
  await expect(row.getByRole('region', { name: 'Text of version 3' })).toContainText('Many chairs are empty.');
  await expect(row.getByText('Earlier versions')).toBeFocused();
  await expect(row.getByRole('button', { name: 'Approve version 3' })).toBeEnabled();

  await row.getByRole('button', { name: 'Bring version 2 back' }).click();
  await expect(row).toContainText(/Approved · version 4/);
  await expect(row.getByRole('button', { name: /^Approve version/ })).toHaveCount(0);
  await expect(row.getByRole('listitem').filter({ hasText: /^Version/ })).toHaveCount(3);
});

test('a version does not come back over a change nobody on the page has read', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = await openArticle(page, hours);
  await row.getByText('Earlier versions').click();
  await expect(row.getByRole('button', { name: 'Bring version 1 back' })).toBeVisible();
  await savedByAnother(page, hours, 'The words of a colleague.');
  await row.getByRole('button', { name: 'Bring version 1 back' }).click();
  await expect(row.getByRole('alert')).toHaveText('The article changed since revision 2. Read it again.');
  await expect(row.getByRole('region', { name: 'Text of version 3' })).toHaveText('The words of a colleague.');
});

test('while an article, its versions or a brief are read, the page says so', async ({ page, openAs }) => {
  let letGo = () => {};
  const held = new Promise<void>((done) => {
    letGo = done;
  });
  await page.route(/\/content\/(articles\/|headlines\/[^/]+\/brief)/, async (route) => {
    await held;
    await route.continue();
  });
  await openAs('content', content);
  const row = rowOf(articlesOf(page), hours);
  await row.getByRole('button', { name: 'Open' }).click();
  await expect(row.getByText('Loading the article…')).toBeVisible();
  await expect(row.getByRole('button', { name: /^Approve version/ })).toHaveCount(0);
  const queued = rowOf(queueOf(page), noShows);
  await queued.getByRole('button', { name: 'Add article' }).click();
  await queued.getByText('What the article must follow').click();
  await expect(queued.getByText('Loading the brief…')).toBeVisible();
  letGo();
  await expect(row.getByText('Written by')).toBeVisible();
  await expect(page.getByText('Loading the article…')).toHaveCount(0);

  await page.route('**/versions?**', () => undefined);
  await row.getByText('Earlier versions').click();
  await expect(row.getByText('Loading versions…')).toBeVisible();
});

test('articles that cannot be read are no empty list', async ({ page, openAs }) => {
  const message = 'The database did not answer. Try again in a minute.';
  await page.route(`**${api}/articles?**`, (route) => route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message } }));
  await openAs('content', content);
  await expect(articlesOf(page).getByRole('alert')).toHaveText(message);
  await expect(page.getByText('No article yet')).toHaveCount(0);
  await expect(articlesOf(page).locator('.counter')).toHaveCount(0);
});

test('an article that cannot be read says why', async ({ page, openAs }) => {
  await openAs('content', content);
  const { id } = await kept(page, hours);
  const message = 'Article was not found.';
  await page.route(`**${api}/articles/${id}`, (route) => route.fulfill({ status: 404, json: { status: 404, code: 'not_found', message } }));
  const row = rowOf(articlesOf(page), hours);
  await row.getByRole('button', { name: 'Open' }).click();
  await expect(row.getByRole('alert')).toHaveText(message);
  await expect(row.getByRole('button', { name: 'Edit' })).toHaveCount(0);
});

test('450 headlines and 450 articles are all there, and the counters say so', async ({ page, openAs }) => {
  test.slow();
  await openAs('content-long', content);
  await expect(articlesOf(page).locator('.counter')).toHaveText('450');
  await expect(headlinesOf(articlesOf(page))).toHaveCount(450);
  await expect(headlinesOf(queueOf(page))).toHaveCount(450);
  await expect(queueOf(page).getByLabel('Position 450')).toBeVisible();
  await expect(countOf(page, 'Scheduled')).toHaveText('450');
  await expect(countOf(page, 'Written')).toHaveText('450');
});

test('a list that breaks off in the middle is not shown as the whole one', async ({ page, openAs }) => {
  const message = 'The database did not answer. Try again in a minute.';
  await page.route(`**${api}/articles?**offset=200**`, (route) => route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message } }));
  await openAs('content-long', content);
  await expect(articlesOf(page).getByRole('alert')).toHaveText(message);
  await expect(headlinesOf(articlesOf(page))).toHaveCount(0);
});

test('a viewer reads and copies an article, and cannot approve or change it', async ({ page, openAs }) => {
  await openAs('content-viewer', content);
  const row = await openArticle(page, hours);
  await expect(row.getByRole('button', { name: 'Copy Markdown' })).toBeVisible();
  await expect(row.getByRole('button', { name: /^(Approve|Edit)/ })).toHaveCount(0);
});
