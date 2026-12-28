// SPDX-License-Identifier: Apache-2.0
// Pinler writes the article of a headline and the mini-tool of an article with a connected model: what it uses comes
// first, one click starts one attempt, and a person reads what became of it.
import type { Page } from '@playwright/test';
import { expect, test } from './browser.ts';
import { loseFirstAnswer } from './lost-answer.ts';

const content = '/projects/harbor-cafe/content';
const api = '/api/v1/projects/harbor-cafe/content';
const noShows = 'How to cut no-shows at a salon';
const hours = 'Opening hours that fill the chair';
const waitingList = 'A waiting list that fills gaps';
const uses = 'One attempt uses at most 32,000 tokens in the answer, on your account at Made-up Models. That costs at most $0.48.';

const panelOf = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
const rowOf = (page: Page, panel: string, headline: string) =>
  panelOf(page, panel)
    .getByRole('listitem')
    .filter({ has: page.getByRole('heading', { name: headline, exact: true }) });

async function openArticle(page: Page, headline: string) {
  const row = rowOf(page, 'Articles', headline);
  await row.getByRole('button', { name: 'Open' }).click();
  return row.getByRole('region', { name: 'Mini-tool' });
}

async function articleOf(page: Page, headline: string) {
  const listed: { id: string; title: string }[] = await (await page.request.get(`${api}/articles`)).json();
  return listed.find(({ title }) => title === headline);
}

/** The writing under way ends as the worker of the server ends it. */
const ends = (page: Page, failed = false) => page.request.post('/stand-in/written', { data: { project: 'harbor-cafe', failed } });

/** The requests that start an attempt, as the page sends them. */
function startsOf(page: Page) {
  const started: { key: string | undefined; body: unknown }[] = [];
  page.on('request', (request) => {
    const isStart = request.method() === 'POST' && request.url().endsWith('/write');
    if (isStart) started.push({ key: request.headers()['idempotency-key'], body: request.postDataJSON() });
  });
  return started;
}

test('a person reads what an article uses, asks for it with the keys alone, and finds the draft under Articles', async ({ page, openAs }) => {
  await openAs('content', content);
  const starts = startsOf(page);
  const row = rowOf(page, 'Writing queue', noShows);
  await row.getByRole('button', { name: 'Add article' }).press('Enter');
  await expect(row.getByText('Pinler can write it with Made-up writer on your key. The draft lands under Articles with its checks.')).toBeVisible();
  await expect(row.getByText(uses)).toContainText('It counts as one metered run, also when it fails. 7 of 10 are used this month.');
  expect(starts).toEqual([]);

  await row.getByRole('button', { name: 'Write it with Made-up writer' }).press('Enter');
  await expect(row.getByText('Made-up writer starts on it in a moment.')).toBeVisible();
  await expect(row.getByRole('heading', { name: noShows })).toBeFocused();
  await expect(row.getByRole('button')).toHaveCount(0);
  expect(starts).toEqual([{ key: expect.any(String), body: { writerId: 'made-up-writer' } }]);

  await ends(page);
  await expect(row).toHaveCount(0, { timeout: 15_000 });
  await expect(rowOf(page, 'Articles', noShows)).toContainText(/Draft · version 1/);
});

test('an attempt that failed says why, and the headline can be written again', async ({ page, openAs }) => {
  await openAs('content', content);
  const row = rowOf(page, 'Writing queue', 'Deposit policies clients accept');
  await expect(row.getByText('Made-up writer is writing it. This takes a minute or two.')).toBeVisible();
  await ends(page, true);
  const reason = 'The last attempt failed. Made-up Models answered that the account has no credit left.';
  await expect(row.getByText(reason)).toBeVisible({ timeout: 15_000 });
  await row.getByRole('button', { name: 'Add article' }).click();
  await row.getByRole('button', { name: 'Write it with Made-up writer' }).click();
  await expect(row.getByText('Made-up writer starts on it in a moment.')).toBeVisible();
  await expect(row.getByText(reason)).toHaveCount(0);
});

test('a second click after a lost answer pays for one article only', async ({ page, openAs, problems }) => {
  await openAs('content', content);
  await loseFirstAnswer(page, `**${api}/headlines/*/write`);
  const starts = startsOf(page);
  const row = rowOf(page, 'Writing queue', noShows);
  await row.getByRole('button', { name: 'Add article' }).click();
  const button = row.getByRole('button', { name: 'Write it with Made-up writer' });
  await button.click();
  await expect(row.getByRole('alert')).toBeVisible();
  await button.click();
  await expect(row.getByText('Made-up writer starts on it in a moment.')).toBeVisible();
  expect(starts).toHaveLength(2);
  expect(starts[1]?.key).toBe(starts[0]?.key);
  problems.length = 0;
});

test('without a price nothing can start', async ({ page, openAs }) => {
  const message = 'Connect this writing model first.';
  await page.route(`**${api}/headlines/*/writing/price?**`, (route) => route.fulfill({ status: 409, json: { status: 409, code: 'not_connected', message } }));
  await openAs('content', content);
  const row = rowOf(page, 'Writing queue', noShows);
  await row.getByRole('button', { name: 'Add article' }).click();
  await expect(row.getByRole('alert')).toHaveText(message);
  await expect(row.getByRole('button', { name: 'Write it with Made-up writer' })).toBeDisabled();
  await expect(row.getByRole('button', { name: 'Save the draft' })).toBeEnabled();
});

test('a month without a run left starts neither an article nor a mini-tool', async ({ page, openAs }) => {
  await page.route(`**${api}/**/price?**`, async (route) => {
    const price = await (await route.fetch()).json();
    await route.fulfill({ json: { ...price, month: { ...price.month, reservedUnits: 10, remaining: 0 } } });
  });
  await openAs('content', content);
  const sentence = 'All 10 metered runs of this month are used, so no attempt can start. The count begins again next month.';
  const row = rowOf(page, 'Writing queue', noShows);
  await row.getByRole('button', { name: 'Add article' }).click();
  await expect(row.getByText(sentence)).toBeVisible();
  await expect(row.getByRole('button', { name: 'Write it with Made-up writer' })).toBeDisabled();
  await expect(row.getByRole('button', { name: 'Save the draft' })).toBeEnabled();
  const tool = await openArticle(page, hours);
  await tool.getByRole('button', { name: 'Write it for me' }).click();
  await tool.getByLabel('What the tool does').fill('A tip calculator for salon bookings');
  await tool.getByRole('button', { name: 'See what it uses' }).click();
  await expect(tool.getByText(sentence)).toBeVisible();
  await expect(tool.getByRole('button', { name: 'Write it with Made-up writer' })).toBeDisabled();
});

test('without a connected model both places say where to connect one', async ({ page, openAs }) => {
  await openAs('content', content);
  const off = await page.request.patch('/api/v1/providers/made-up-writer/settings', { data: { enabled: false } });
  expect(off.ok()).toBe(true);
  await page.reload();
  const row = rowOf(page, 'Writing queue', noShows);
  await row.getByRole('button', { name: 'Add article' }).click();
  await expect(row.getByText('Pinler can also write it for you: connect a writing model with your own key.')).toBeVisible();
  const tool = await openArticle(page, hours);
  await tool.getByRole('button', { name: 'Write it for me' }).click();
  await expect(tool).toContainText('Pinler writes the tool with a model you connect with your own key: connect a writing model, then come back here.');
  await tool.getByRole('link', { name: 'connect a writing model' }).click();
  await expect(page).toHaveURL('/projects/harbor-cafe/providers#writing-models');
});

test('with two models a person picks the one that writes', async ({ page, openAs }) => {
  await page.route('**/api/v1/providers', async (route) => {
    const listed: { id: string; name: string; kind: string }[] = await (await route.fetch()).json();
    const writer = listed.find(({ kind }) => kind === 'writing');
    await route.fulfill({ json: [...listed, { ...writer, id: 'second-writer', name: 'Second writer' }] });
  });
  await openAs('content', content);
  const row = rowOf(page, 'Writing queue', noShows);
  await row.getByRole('button', { name: 'Add article' }).click();
  const priced = page.waitForRequest((request) => request.url().endsWith('/writing/price?writerId=second-writer'));
  await row.getByLabel('Writing model').selectOption('Second writer');
  await priced;
  const asked = page.waitForRequest((request) => request.url().endsWith('/write'));
  await row.getByRole('button', { name: 'Write it with Second writer' }).click();
  expect((await asked).postDataJSON()).toEqual({ writerId: 'second-writer' });
});

const calculator =
  '<label>Empty chairs a week <input id="c" type="number" value="4"></label> ' +
  '<button type="button" id="go">Work it out</button><p id="o"></p>' +
  '<script>go.onclick = () => { o.textContent = "About " + Number(c.value) * 35 * 52 + " a year"; };</script>';

/**
 * The rule of the server for its own pages: they run no script but the app's, which carries the nonce of the page. A
 * frame filled from a text would obey the same rule and run nothing.
 */
async function withThePolicyOfTheServer(page: Page) {
  const policy = "default-src 'self'; script-src 'self' 'nonce-pinler-nonce'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; object-src 'none'; base-uri 'self'";
  await page.route(`**${content}`, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ response: answer, headers: { ...answer.headers(), 'content-security-policy': policy } });
  });
}

test('adds a mini-tool to an article and runs it in its sandboxed frame', async ({ page, openAs }) => {
  await withThePolicyOfTheServer(page);
  await openAs('content', content);
  const tool = await openArticle(page, hours);
  await expect(tool.getByText('No mini-tool. Add a small calculator or checker that runs on the page after the opening paragraph.')).toBeVisible();
  await tool.getByRole('button', { name: 'Add a mini-tool' }).click();
  await expect(tool.getByLabel('Name')).toBeFocused();
  await tool.getByLabel('Name').fill('No-show cost calculator');
  await tool.getByLabel('Height').fill('90');
  await tool.getByLabel('Tool in HTML').fill(calculator);
  await tool.getByRole('button', { name: 'Save the tool' }).click();
  await expect(tool.getByText('Give a height from 120 to 2000 pixels.')).toBeVisible();
  await expect(tool.getByLabel('Height')).toBeFocused();
  await tool.getByLabel('Height').fill('220');
  await tool.getByRole('button', { name: 'Save the tool' }).click();

  await expect(tool.getByText('No-show cost calculator · 220 pixels high')).toContainText('written by you');
  await expect(tool.getByRole('heading', { name: 'Mini-tool' })).toBeFocused();
  await expect(rowOf(page, 'Articles', hours)).toContainText(/Draft · version 3/);
  const shown = tool.locator('iframe[title="No-show cost calculator"]');
  await expect(shown).toHaveAttribute('sandbox', 'allow-scripts');
  await expect(shown).toHaveAttribute('src', /\/tool\/page\?revision=3$/);
  const frame = tool.frameLocator('iframe[title="No-show cost calculator"]');
  await frame.getByLabel('Empty chairs a week').fill('3');
  await frame.getByRole('button', { name: 'Work it out' }).click();
  await expect(frame.getByText('About 5460 a year')).toBeVisible();
});

test('a person meets the tool, who wrote it and its code before the approval', async ({ page, openAs }) => {
  await openAs('content', content);
  const article = await articleOf(page, hours);
  const html = `${calculator}<p>Half an hour is 35.</p>`;
  const set = { revision: 2, origin: 'agent', title: 'No-show cost calculator', html, height: 220 };
  await page.request.put(`${api}/articles/${article?.id}/tool`, { data: set });
  await page.reload();
  const tool = await openArticle(page, hours);
  await expect(tool.getByText('No-show cost calculator · 220 pixels high')).toContainText('written by your agent');
  await tool.getByText(`Code of the tool, ${html.length} characters`).press('Enter');
  const code = tool.locator('pre');
  await expect(code).toHaveText(html);
  const approve = rowOf(page, 'Articles', hours).getByRole('button', { name: 'Approve version 3' });
  const [shown, read, asked] = await Promise.all([tool.locator('iframe').boundingBox(), code.boundingBox(), approve.boundingBox()]);
  const bottomOf = (box: { y: number; height: number } | null) => (box ? box.y + box.height : Number.POSITIVE_INFINITY);
  expect(asked?.y).toBeGreaterThan(bottomOf(shown));
  expect(asked?.y).toBeGreaterThan(bottomOf(read));
});

test('a mini-tool with a check marked to fix does not run, and a person can take it off the article', async ({ page, openAs }) => {
  await openAs('content', content);
  const tool = await openArticle(page, hours);
  await tool.getByRole('button', { name: 'Add a mini-tool' }).click();
  await tool.getByLabel('Name').fill('Rates');
  await tool.getByLabel('Tool in HTML').fill('<script>fetch("/rates")</script>');
  await tool.getByRole('button', { name: 'Save the tool' }).click();
  await expect(rowOf(page, 'Articles', hours)).toContainText('To fix: The mini-tool calls the network (fetch), which its frame blocks.');
  await expect(tool.getByText('The tool runs here once its checks marked to fix are fixed.')).toBeVisible();
  await expect(tool.locator('iframe')).toHaveCount(0);
  await tool.getByRole('button', { name: 'Remove the tool' }).click();
  await expect(tool.getByRole('button', { name: 'Add a mini-tool' })).toBeVisible();
  await expect(tool.getByRole('heading', { name: 'Mini-tool' })).toBeFocused();
});

test('a tool goes into the version somebody saved meanwhile only when the person saves again', async ({ page, openAs }) => {
  await openAs('content', content);
  const tool = await openArticle(page, hours);
  await tool.getByRole('button', { name: 'Add a mini-tool' }).click();
  await tool.getByLabel('Name').fill('Rates');
  await tool.getByLabel('Tool in HTML').fill('<p>35 for half an hour</p>');
  const article = await articleOf(page, hours);
  await page.request.patch(`${api}/articles/${article?.id}`, { data: { revision: 2, markdown: 'The words of a colleague.' } });
  await tool.getByRole('button', { name: 'Save the tool' }).click();
  await expect(tool.getByRole('alert')).toHaveText('The article changed since revision 2. Read it again.');
  await expect(tool.getByText('Version 3 was saved while you were editing. Save again to put your tool into it.')).toBeVisible();
  await expect(rowOf(page, 'Articles', hours).getByRole('region', { name: 'Text of version 3' })).toHaveText('The words of a colleague.');
  await tool.getByRole('button', { name: 'Save the tool' }).click();
  await expect(tool.getByText('Rates · 480 pixels high')).toBeVisible();
  await expect(rowOf(page, 'Articles', hours).getByRole('region', { name: 'Text of version 4' })).toHaveText('The words of a colleague.');
});

test('a model writes a mini-tool after the person read what this request uses, and it comes back as a version to approve', async ({
  page,
  openAs,
}) => {
  await openAs('content', content);
  const starts = startsOf(page);
  const tool = await openArticle(page, hours);
  await tool.getByRole('button', { name: 'Write it for me' }).click();
  const description = tool.getByLabel('What the tool does');
  await expect(description).toBeFocused();
  await description.fill('A tip calculator');
  await tool.getByRole('button', { name: 'See what it uses' }).click();
  const price = tool.getByRole('group', { name: 'What writing the tool uses' });
  await expect(price).toBeFocused();
  await expect(price.getByText(uses)).toBeVisible();
  await expect(description).toHaveAttribute('readonly');
  await price.getByRole('button', { name: 'Change the description' }).click();
  await expect(description).toBeFocused();
  await description.fill('A tip calculator for salon bookings');
  expect(starts).toEqual([]);
  await description.press('Tab');
  await tool.getByRole('button', { name: 'See what it uses' }).click();
  await price.getByRole('button', { name: 'Write it with Made-up writer' }).click();

  await expect(tool.getByText('Made-up writer starts on the tool in a moment.')).toBeVisible();
  await expect(tool.getByRole('button', { name: 'Write it for me' })).toHaveCount(0);
  const asked = { writerId: 'made-up-writer', description: 'A tip calculator for salon bookings' };
  expect(starts).toEqual([{ key: expect.any(String), body: asked }]);
  await ends(page);
  const told = 'Made-up writer wrote the tool in version 3. Try it here, then approve the article. It used 3,600 tokens on your model account.';
  await expect(tool.getByText(told)).toBeVisible({ timeout: 15_000 });
  await expect(tool.locator('iframe[title="Made-up tip calculator"]')).toBeVisible();
  await expect(rowOf(page, 'Articles', hours)).toContainText(/Draft · version 3/);
  await expect(rowOf(page, 'Articles', hours).getByRole('button', { name: 'Approve version 3' })).toBeEnabled();
});

test('a mini-tool that failed says why and what it used, and its description is there for the next attempt', async ({ page, openAs }) => {
  await openAs('content', content);
  const tool = await openArticle(page, waitingList);
  await tool.getByRole('button', { name: 'Write it for me' }).click();
  await tool.getByLabel('What the tool does').fill('A waiting list of four people');
  await tool.getByRole('button', { name: 'See what it uses' }).click();
  await tool.getByRole('button', { name: 'Write it with Made-up writer' }).click();
  await expect(tool.getByText('Made-up writer starts on the tool in a moment.')).toBeVisible();
  await ends(page, true);
  const reason = 'The last attempt to write the tool failed. The model answered with something other than a page. Ask again.';
  await expect(tool.getByText(reason)).toBeVisible({ timeout: 15_000 });
  await expect(tool.getByText('It used 3,600 tokens on your model account.')).toBeVisible();
  await tool.getByRole('button', { name: 'Write it for me' }).click();
  await expect(tool.getByLabel('What the tool does')).toHaveValue('A waiting list of four people');
});
