// SPDX-License-Identifier: Apache-2.0
// The questions Ever SI answers itself, from what the features of the build know of a project: with a model and without
// one, in the conversation, and nothing that costs money before a person has seen its price.
import type { Locator, Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { countOf, loseFirstAnswer } from './lost-answer.ts';

const project = '/projects/harbor-cafe';
const phone = { width: 360, height: 780 };
/** Where the pictures of the panel go when a person asks for them. */
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;
const questions = [
  'Start new research',
  'Summarize visibility',
  'Find buyer questions with citation gaps',
  'Review recent site audits',
  'Review the action plan',
  'Show recent research',
  'Show saved checks',
  'Find research briefs',
  'Find text in recent evidence',
];

async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png` });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

const chatOf = (page: Page) => page.getByRole('complementary', { name: 'Ever SI', exact: true });
const ownOf = (chat: Locator) => chat.getByRole('region', { name: 'Questions Pinler answers itself' });
/** The newest answer of the conversation. */
const answerOf = (chat: Locator) => chat.locator('li[data-author="assistant"]').last();

async function openChat(page: Page): Promise<Locator> {
  await page.getByRole('navigation', { name: 'Project navigation' }).getByRole('button', { name: 'Ever SI', exact: true }).click();
  const chat = chatOf(page);
  await expect(chat).toBeVisible();
  return chat;
}

/** Asks from the list of a new chat, or from the menu once the conversation has begun. */
async function ask(page: Page, chat: Locator, question: string) {
  const menu = chat.getByRole('button', { name: 'Questions Pinler answers itself' });
  if (await menu.isVisible()) {
    await menu.click();
    await page.getByRole('menuitem', { name: question, exact: true }).click();
  } else {
    await ownOf(chat).getByRole('button', { name: question, exact: true }).click();
  }
  await expect(chat.locator('li[data-author="person"]').last()).toContainText(question);
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

for (const [scene, model] of [
  ['chat-no-model', 'without'],
  ['chat', 'with'],
] as const) {
  test(`every question is offered ${model} a model, and answered in the conversation`, async ({ page, openAs }, testInfo) => {
    await openAs(scene, `${project}/overview`);
    const chat = await openChat(page);
    await expect(ownOf(chat).getByRole('button')).toHaveText(questions);
    await expect(chat.getByText('No workspace model configured.')).toHaveCount(scene === 'chat' ? 0 : 1);
    await expect(chat.getByRole('link', { name: 'Set up a workspace model' })).toHaveCount(scene === 'chat' ? 0 : 1);
    await inBothThemes(page, `own-questions-${model}-model`, testInfo.project.name);

    await ask(page, chat, 'Summarize visibility');
    const summary = answerOf(chat);
    await expect(summary).toContainText(/In the past 30 days there were \d+ completed research runs, \d+ in progress, and \d+ failed\./);
    await expect(summary).toContainText('Brand cited in 9 of 24 samples with known citation coverage. Brand mentioned in 15 of 24 samples with a known mention result.');
    await expect(summary).toContainText('Checks that returned no answer: 6.');
    await expect(summary).toContainText('Position 1. Ranked in 4 of 4 samples.');
    await expect(summary.getByRole('link', { name: 'Rank evidence for harbor cafe' })).toHaveAttribute('href', /\/runs\/[^/#]+#finding-\d+$/);
    await expect(page.locator('li[data-author="person"]').last()).toBeFocused();
    await inBothThemes(page, `own-answer-${model}-model`, testInfo.project.name);

    await page.setViewportSize(phone);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await inBothThemes(page, `own-answer-${model}-model-phone`, testInfo.project.name);
    await chat.getByRole('button', { name: 'New chat' }).click();
    await expect(ownOf(chat).getByRole('button')).toHaveText(questions);
    await inBothThemes(page, `own-questions-${model}-model-phone`, testInfo.project.name);
  });
}

test('runs, actions, audits and briefs are named with the way to each', async ({ page, openAs }, testInfo) => {
  // Four answers, each scanned in both themes: about 45 s in WebKit on a machine with nothing else to do.
  test.slow();
  await openAs('chat-no-model', `${project}/overview`);
  const chat = await openChat(page);
  await ask(page, chat, 'Show recent research');
  await expect(answerOf(chat)).toContainText('Most recent research runs. Select a run to inspect its evidence and prepare a brief.');
  await answerOf(chat).getByRole('button', { name: /^Prepare brief/ }).first().click();
  const prepared = answerOf(chat).getByRole('link', { name: 'Open prepared brief' });
  await expect(prepared).toBeFocused();
  await expect(prepared).toHaveAttribute('href', /\/briefs#brief-/);
  await inBothThemes(page, 'own-runs', testInfo.project.name);

  await ask(page, chat, 'Review the action plan');
  await expect(answerOf(chat).getByRole('listitem').first()).toContainText(/(High|Medium|Low) priority · /);
  // Its question stands on top, so the answer is there to read without a scroll.
  await expect(chat.locator('li[data-author="person"]').last()).toBeInViewport({ ratio: 1 });
  await expect(answerOf(chat).getByRole('listitem').first()).toBeInViewport({ ratio: 1 });
  await expect(answerOf(chat).getByRole('link', { name: 'View action plan' })).toHaveAttribute('href', `${project}/actions`);
  await inBothThemes(page, 'own-actions', testInfo.project.name);

  await ask(page, chat, 'Review recent site audits');
  await expect(answerOf(chat).getByRole('listitem').first()).toContainText(/pages? inspected · /);
  await expect(answerOf(chat).getByRole('link', { name: 'Open site audit history' })).toHaveAttribute('href', `${project}/audit-history/history`);
  await inBothThemes(page, 'own-audits', testInfo.project.name);

  await ask(page, chat, 'Find research briefs');
  await expect(answerOf(chat)).toContainText('Recent research briefs and their evidence are available below.');
  await answerOf(chat).getByRole('listitem').first().getByRole('link').click();
  await expect(page).toHaveURL(new RegExp(`${project}/briefs#brief-`));
  await expect(chat).toBeVisible();
});

test('a project without research says so in every answer, and where to begin', async ({ page, openAs }) => {
  const own = '/projects/green-bikes';
  await openAs('chat-no-model', `${own}/overview`);
  const chat = await openChat(page);
  const leadsTo = (name: string, address: string) => expect(answerOf(chat).getByRole('link', { name })).toHaveAttribute('href', `${own}${address}`);
  await ask(page, chat, 'Summarize visibility');
  await expect(answerOf(chat)).toContainText('No rank or answer coverage has been measured in this window.');
  await leadsTo('View visibility dashboard', '/overview');
  await ask(page, chat, 'Find buyer questions with citation gaps');
  await expect(answerOf(chat)).toContainText('No recorded buyer question meets the citation-gap criteria.');
  await ask(page, chat, 'Review recent site audits');
  await expect(answerOf(chat)).toContainText('This project has no saved site audits.');
  await ask(page, chat, 'Review the action plan');
  await expect(answerOf(chat)).toContainText('No recommendations have been recorded for this project.');
  await ask(page, chat, 'Show recent research');
  await expect(answerOf(chat)).toContainText('This project has no recorded research runs.');
  await leadsTo('Start research', '/research');
  await ask(page, chat, 'Show saved checks');
  await expect(answerOf(chat)).toContainText('There are no saved research checks in this project.');
  await leadsTo('Set up a research check', '/research');
  await ask(page, chat, 'Find research briefs');
  await expect(answerOf(chat)).toContainText('No briefs have been prepared. Open a completed run to prepare its evidence brief.');
  await leadsTo('View runs', '/runs');
  await ask(page, chat, 'Find text in recent evidence');
  await answerOf(chat).getByRole('searchbox', { name: 'Find text in recent evidence' }).fill('menu');
  await answerOf(chat).getByRole('button', { name: 'Find evidence' }).click();
  await expect(answerOf(chat).getByRole('status')).toHaveText('This project has no recorded research runs.');
  await leadsTo('View research history', '/runs');
});

test('an answer that cannot be read says why, and the next question is answered', async ({ page, openAs }) => {
  await page.route('**/projects/harbor-cafe/dashboard**', (route) =>
    route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message: 'The figures cannot be read now.' } }),
  );
  await openAs('chat-no-model', `${project}/runs`);
  const chat = await openChat(page);
  await ask(page, chat, 'Summarize visibility');
  await expect(answerOf(chat).getByRole('alert')).toHaveText('The figures cannot be read now.');
  await ask(page, chat, 'Show recent research');
  await expect(answerOf(chat).getByRole('listitem').first()).toBeVisible();
});

test('questions that name a competitor lead to the source that names it', async ({ page, openAs }, testInfo) => {
  await openAs('chat-no-model', `${project}/overview`);
  const chat = await openChat(page);
  await ask(page, chat, 'Find buyer questions with citation gaps');
  const answer = answerOf(chat);
  await expect(answer).toContainText('Showing 2 of 2 buyer questions where a complete source list cited a competing site and omitted the project.');
  await expect(answer.getByRole('listitem')).toContainText(['6 qualifying samples · pier-kitchen.example.com', '1 qualifying sample']);
  await expect(answer).toContainText('Samples with no source list · 4');
  await expect(answer).toContainText('Samples with a partial source list · 2');
  await inBothThemes(page, 'own-gaps', testInfo.project.name);
  await answer.getByRole('link', { name: 'Where can I get breakfast near the harbor?' }).click();
  await expect(page).toHaveURL(new RegExp(`${project}/runs/[^/#]+#finding-2$`));
});

test('words are found in the findings of the newest runs', async ({ page, openAs }, testInfo) => {
  await openAs('chat-no-model', `${project}/overview`);
  const chat = await openChat(page);
  await ask(page, chat, 'Find text in recent evidence');
  const answer = answerOf(chat);
  await answer.getByRole('searchbox', { name: 'Find text in recent evidence' }).fill('Harbor');
  await page.keyboard.press('Enter');
  await expect(answer.getByRole('status')).toContainText(/Matching evidence from the latest \d+ research runs\./);
  await expect(answer.getByRole('listitem').first().getByRole('link')).toHaveAttribute('href', /\/runs\/[^/#]+#finding-\d+$/);
  await inBothThemes(page, 'own-find', testInfo.project.name);
  await answer.getByRole('searchbox', { name: 'Find text in recent evidence' }).fill('lighthouse');
  await answer.getByRole('button', { name: 'Find evidence' }).click();
  await expect(answer.getByRole('status')).toContainText(/No matching evidence in the latest \d+ research runs\./);
});

test('new research starts only after its price, and once when the answer gets lost', async ({ page, openAs }, testInfo) => {
  await openAs('chat-no-model', `${project}/overview`);
  const before = await countOf(page, 'harbor-cafe', 'runs');
  const chat = await openChat(page);
  await ask(page, chat, 'Start new research');
  const answer = answerOf(chat);
  await expect(answer).toContainText('Choose a provider and operation to estimate a new research run.');
  await inBothThemes(page, 'own-start', testInfo.project.name);
  await answer.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
  await answer.getByLabel('Pages to read').fill('5');
  await answer.getByRole('button', { name: 'Estimate run' }).click();

  const estimate = answer.getByRole('region', { name: 'Research run estimate' });
  await expect(estimate.getByRole('heading')).toBeFocused();
  await expect(estimate.getByRole('status')).toContainText('At most $0.01');
  await estimate.getByText('Review inputs').click();
  await expect(estimate.getByRole('definition').first()).toHaveText('https://harbor-cafe.example.com/menu');
  await inBothThemes(page, 'own-start-price', testInfo.project.name);
  expect(await countOf(page, 'harbor-cafe', 'runs')).toBe(before);
  await estimate.getByRole('button', { name: 'Edit inputs' }).click();
  await expect(answer.getByLabel('Pages to read')).toHaveValue('5');
  await answer.getByRole('button', { name: 'Estimate run' }).click();

  await loseFirstAnswer(page, '**/projects/harbor-cafe/runs');
  await estimate.getByRole('button', { name: 'Confirm research run' }).click();
  await expect(estimate.getByRole('alert')).toBeVisible();
  // Closing the chat keeps what it holds.
  await chat.getByRole('button', { name: 'Close Ever SI' }).click();
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  await estimate.getByRole('button', { name: 'Confirm research run' }).click();
  await expect(answer.getByText('Research run submitted.')).toBeVisible();
  const evidence = answer.getByRole('link', { name: 'Open research evidence' });
  await expect(evidence).toBeFocused();
  expect(await countOf(page, 'harbor-cafe', 'runs')).toBe(before + 1);
  await evidence.click();
  await expect(page).toHaveURL(new RegExp(`${project}/runs/00000000-0000-4000-8000-000000006001$`));
});

test('a saved check runs from the conversation after its price and a yes', async ({ page, openAs }, testInfo) => {
  await openAs('chat-no-model', `${project}/overview`);
  const before = await countOf(page, 'harbor-cafe', 'runs');
  const chat = await openChat(page);
  await ask(page, chat, 'Show saved checks');
  const check = answerOf(chat).getByRole('listitem').first();
  const run = check.getByRole('button', { name: 'Run The menu page' });
  await run.click();
  await expect(check.getByText('Running this check may consume provider credits.')).toBeVisible();
  await check.getByRole('button', { name: 'Cancel' }).click();
  await expect(run).toBeFocused();
  await run.click();
  await expect(check.getByRole('button', { name: 'Confirm run' })).toBeEnabled();
  await inBothThemes(page, 'own-check', testInfo.project.name);
  expect(await countOf(page, 'harbor-cafe', 'runs')).toBe(before);
  await check.getByRole('button', { name: 'Confirm run' }).click();
  await expect(check.getByRole('link', { name: 'Open research run' })).toBeFocused();
  expect(await countOf(page, 'harbor-cafe', 'runs')).toBe(before + 1);
});

test('a question Pinler answers itself keeps its place between the messages of a model', async ({ page, openAs }) => {
  await openAs('chat', `${project}/overview`);
  const chat = await openChat(page);
  await ask(page, chat, 'Review the action plan');
  await expect(answerOf(chat).getByRole('link', { name: 'View action plan' })).toBeVisible();
  await chat.getByRole('textbox', { name: 'Research question' }).fill('Which links does the home page have?');
  await page.keyboard.press('Enter');
  await expect(chat.getByRole('button', { name: 'Run it' })).toBeVisible();
  await expect(chat.locator('li[data-author="person"]')).toContainText(['Review the action plan', 'Which links does the home page have?']);
  await ask(page, chat, 'Find research briefs');
  // What the model waits for can still be decided.
  await chat.getByRole('button', { name: 'Skip' }).click();
  await expect(chat.getByText('The run was skipped, as you said.')).toBeVisible();
  await expect(chat.locator('li[data-author="person"]')).toContainText(['Review the action plan', 'Which links does the home page have?', 'Find research briefs']);
});
