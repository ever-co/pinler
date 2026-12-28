// SPDX-License-Identifier: Apache-2.0
// The questions of a project, their schedule and the pages answers cite. The first two tests walk the steps of the old
// app; the answers they need are recorded in the stand-in, where the old ones ran an import.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const mentions = '/projects/harbor-cafe/mentions';
const listPath = '/api/v1/projects/harbor-cafe/buyer-questions';

const panelOf = (page: Page, name: string) => page.getByRole('region', { name });
const questionsOf = (page: Page) => panelOf(page, 'Buyer questions');
const scheduleOf = (page: Page) => panelOf(page, 'Ask them on a schedule');
const citedOf = (page: Page) => panelOf(page, 'Pages answers cite');

async function capture(page: Page, prompt: string, citations: string[]) {
  const recorded = await page.request.post('/stand-in/answers', { data: { project: 'harbor-cafe', prompt, citations } });
  expect(recorded.ok()).toBe(true);
}

async function save(page: Page, revision: number, questions: string[], competitors: string[] = []) {
  const saved = await page.request.put(listPath, { data: { revision, questions, competitors } });
  expect(saved.ok()).toBe(true);
}

/** Three questions with a schedule each, as the first test leaves them. */
async function scheduled(page: Page) {
  await save(page, 0, ['Which salon booking app is best?', 'How do I cut salon no-shows?', 'What is the best salon booking software?'], [
    'rival.example',
  ]);
  const input = { providerId: 'made-up-answers', options: {}, intervalMinutes: 20_160, confirm: true, revision: 1 };
  const tracked = await page.request.post(`${listPath}/track`, { data: input });
  expect(tracked.ok()).toBe(true);
}

test('keeps buyer questions, and schedules them after a cost preview', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await page.goto(mentions);
  const questions = questionsOf(page);
  await questions.getByLabel(/^Questions, one per line/).fill('Which salon booking app is best?\nHow do I cut salon no-shows?');
  await questions.getByLabel(/^Competitor sites, one per line/).fill('https://www.Rival.example/pricing');
  await questions.getByRole('button', { name: 'Suggest questions' }).click();
  await questions.getByRole('button', { name: 'Add What is the best salon booking software?' }).click();
  await expect(questions.getByText(/3 of 50/)).toBeVisible();
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('Read against rival.example.')).toBeVisible();
  await expect(questions.getByText('Not asked on a schedule yet.')).toHaveCount(3);

  const schedule = scheduleOf(page);
  await expect(schedule.getByLabel('Answer route')).toHaveValue('made-up-answers');
  await expect(schedule.getByLabel('Ask')).toHaveValue('20160');
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await expect(schedule.getByText('3 new schedules, about 6 runs every 30 days.')).toBeVisible();
  await schedule.getByRole('button', { name: 'Schedule 3 questions' }).click();
  await expect(schedule.getByText('Scheduled 3 questions.', { exact: false })).toBeVisible();
  await expect(questions.getByText(/Made-up answers, every 2 weeks/)).toHaveCount(3);
});

test('questions asked on a schedule get the new competitors after a preview', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await scheduled(page);
  await page.goto(mentions);
  const questions = questionsOf(page);
  const schedule = scheduleOf(page);
  await expect(questions.getByText(/Made-up answers, every 2 weeks/)).toHaveCount(3);
  await questions.getByRole('button', { name: 'Edit questions' }).click();
  await questions.getByLabel(/^Competitor sites, one per line/).fill('rival.example\nbookfast.example');
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('Read against rival.example, bookfast.example.')).toBeVisible();
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await expect(schedule.getByText('3 of them get the current product name and competitors.', { exact: false })).toBeVisible();
  const reread = page.waitForResponse((answer) => answer.url().includes('/buyer-questions') && answer.request().method() === 'GET');
  await schedule.getByRole('button', { name: 'Update 3 questions' }).click();
  await expect(schedule.getByText('Updated 3 questions with the current product name and competitors.', { exact: false })).toBeVisible();
  await reread;
});

test('schedules nothing when the questions changed since the preview', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await scheduled(page);
  await page.goto(mentions);
  const questions = questionsOf(page);
  const schedule = scheduleOf(page);
  await expect(questions.getByText(/Made-up answers, every 2 weeks/)).toHaveCount(3);
  await schedule.getByLabel('Ask').selectOption('20160');
  const reminders = 'Which salon app sends reminders?';
  const current = await (await page.request.get(listPath)).json();
  const kept = current.questions.map((item: { question: string }) => item.question);
  await save(page, current.revision, [...kept, reminders], current.competitors);
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await schedule.getByRole('button', { name: 'Schedule 1 question' }).click();
  await expect(questions.getByText(reminders)).toBeVisible();
  await expect(
    schedule.getByText('The questions changed since the preview, so nothing was scheduled. Preview the runs again.'),
  ).toBeVisible();
  await expect(schedule.getByRole('alert')).toHaveCount(0);
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await expect(
    schedule.getByText('1 new schedule, about 2 runs every 30 days. 3 questions are already asked on this route.'),
  ).toBeVisible();
  await schedule.getByRole('button', { name: 'Schedule 1 question' }).click();
  await expect(schedule.getByText('Scheduled 1 question.', { exact: false })).toBeVisible();
});

test('a removed question pauses its schedule, and says where to resume it', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await scheduled(page);
  await page.goto(mentions);
  const questions = questionsOf(page);
  await expect(questions.getByText(/Made-up answers, every 2 weeks/)).toHaveCount(3);
  await questions.getByRole('button', { name: 'Edit questions' }).click();
  await questions.getByLabel(/^Questions, one per line/).fill('What is the best salon booking software?');
  await expect(
    questions.getByText('You removed 2 questions that are asked on a schedule. Saving pauses their schedules.'),
  ).toBeVisible();
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('Paused 2 schedules of the questions you removed.')).toBeVisible();
  await questions.getByRole('link', { name: 'Resume them under Schedules' }).click();
  await expect(page).toHaveURL(/\/schedules$/);
});

test('lists the pages answers cite, by whose they are, and reads one', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await capture(page, 'Which salon booking app is best?', [
    'https://blog.example.invalid/best-booking',
    'https://rival.example/pricing',
    'https://harbor-cafe.example.com/features',
  ]);
  await capture(page, 'How do I cut salon no-shows?', ['https://blog.example.invalid/best-booking']);
  await save(page, 0, ['Which salon booking app is best?', 'How do I cut salon no-shows?'], ['rival.example']);
  await page.goto(mentions);
  const cited = citedOf(page);
  const blog = cited.locator('li', { hasText: 'blog.example.invalid' });
  await expect(blog.getByText('Cited 2 times for 2 questions', { exact: false })).toBeVisible();
  await expect(cited.getByText(/1–3 of 3/)).toBeVisible();
  await cited.getByLabel('Whose page').selectOption('competitor');
  await expect(cited.getByText('Competitor · rival.example')).toBeVisible();
  await expect(cited.getByText(/1–1 of 1/)).toBeVisible();
  await cited.getByLabel('Whose page').selectOption('');
  await blog.getByRole('button', { name: 'Read the page' }).click();
  await expect(blog.getByText('The page could not be read', { exact: false })).toBeVisible();
  await expect(blog.getByRole('button', { name: 'Read again' })).toBeVisible();
});

test('saves again after the questions changed elsewhere, keeping what was typed', async ({ page, openAs }) => {
  const best = 'Which barber booking app is best?';
  await openAs('mentions', '/projects/harbor-cafe/overview');
  await save(page, 0, [best]);
  await page.goto(mentions);
  const questions = questionsOf(page);
  await questions.getByRole('button', { name: 'Edit questions' }).click();
  await save(page, 1, [best, 'How do barbers cut no-shows?']);
  const typed = `${best}\nWhat does barber software cost?`;
  await questions.getByLabel(/^Questions, one per line/).fill(typed);
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(
    questions.getByText('These questions changed since you opened them. Save again to keep this list, or cancel to see the saved one.'),
  ).toBeVisible();
  await expect(questions.getByLabel(/^Questions, one per line/)).toHaveValue(typed);
  await expect(questions.getByRole('alert')).toHaveCount(0);
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByRole('button', { name: 'Edit questions' })).toBeVisible();
  await expect(questions.getByRole('listitem').filter({ hasText: 'What does barber software cost?' })).toHaveCount(1);
  const saved = await (await page.request.get(listPath)).json();
  expect([saved.revision, saved.questions.map((item: { question: string }) => item.question)]).toEqual([
    3,
    [best, 'What does barber software cost?'],
  ]);
});

test('a project without saved questions opens with the form, and keeps it when somebody else saves first', async ({ page, openAs }) => {
  await openAs('mentions', mentions);
  const questions = questionsOf(page);
  const list = questions.getByLabel(/^Questions, one per line/);
  await expect(list).toBeVisible();
  await expect(questions.getByRole('button', { name: 'Cancel' })).toHaveCount(0);
  await expect(questions.getByRole('button', { name: 'Edit questions' })).toHaveCount(0);
  await expect(scheduleOf(page)).toHaveCount(0);
  await expect(citedOf(page).getByText('No cited pages yet')).toBeVisible();
  await noSeriousFinding(page);

  await save(page, 0, ['Which barber booking app is best?']);
  await list.fill('What does barber software cost?');
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('These questions changed since you opened them.', { exact: false })).toBeVisible();
  await expect(list).toHaveValue('What does barber software cost?');
  await questions.getByRole('button', { name: 'Cancel' }).click();
  await expect(questions.getByRole('listitem').filter({ hasText: 'Which barber booking app is best?' })).toBeVisible();
});

test('a list that is too long is held back with how much to remove, and suggestions join it once', async ({ page, openAs }) => {
  await openAs('mentions', mentions);
  const questions = questionsOf(page);
  const list = questions.getByLabel(/^Questions, one per line/);
  const send = questions.getByRole('button', { name: 'Save questions' });
  await list.fill(Array.from({ length: 52 }, (_question, place) => `Question ${place + 1}?`).join('\n'));
  await expect(questions.getByText(/52 of 50/)).toBeVisible();
  await send.click();
  await expect(questions.getByRole('alert')).toHaveText('Keep 50 questions at most: remove 2.');
  await list.fill('what is  the best SALON booking software?\n\n');
  await questions
    .getByLabel(/^Competitor sites, one per line/)
    .fill(Array.from({ length: 11 }, (_site, place) => `rival-${place}.example`).join('\n'));
  await send.click();
  await expect(questions.getByRole('alert')).toHaveText('Name 10 competitors at most: remove 1.');

  await questions.getByRole('button', { name: 'Suggest questions' }).click();
  const suggested = questions.getByRole('list', { name: 'Suggested questions' });
  await expect(suggested.getByRole('listitem')).toHaveCount(3);
  await expect(suggested.getByRole('listitem').first()).toContainText('From a product category: Salon booking');
  await expect(suggested.getByRole('listitem').first()).toContainText('Added');
  await questions.getByRole('button', { name: 'Add all 2' }).click();
  await expect(list).toHaveValue(
    'what is  the best SALON booking software?\nHow do I take salon bookings online?\nWhat are the alternatives to rival.example?',
  );
  await expect(suggested.getByText('Added', { exact: true })).toHaveCount(3);
});

test('a project with nothing to suggest from says what to do first', async ({ page, openAs }) => {
  await openAs('mentions', '/projects/green-bikes/mentions');
  await questionsOf(page).getByRole('button', { name: 'Suggest questions' }).click();
  await expect(
    questionsOf(page).getByText('Run keyword research, fill in the product profile or name competitors first.', { exact: false }),
  ).toBeVisible();
});

test('routes nobody could read are not shown as questions without a schedule', async ({ page, openAs }) => {
  const routesProblem =
    'Research is not available in this workspace, so the answer routes that ask these questions could not be read.';
  const keywordsProblem = 'Research is not available in this workspace, so its keyword research could not be read.';
  await page.route(`**${listPath}`, async (route) => {
    const answer = await route.fetch();
    const { questions, ...list } = await answer.json();
    const unread = questions.map((item: { question: string }) => ({ question: item.question, routes: [] }));
    await route.fulfill({ response: answer, json: { ...list, questions: unread, routesProblem } });
  });
  await page.route(`**${listPath}/suggestions`, async (route) => {
    const answer = await route.fetch();
    const { suggestions, sources } = await answer.json();
    await route.fulfill({ response: answer, json: { suggestions, sources: { ...sources, keywordRuns: 0, keywordsProblem } } });
  });
  await openAs('mentions-full', mentions);
  const questions = questionsOf(page);
  await expect(questions.getByText(routesProblem)).toBeVisible();
  await expect(questions.getByText('Not asked on a schedule yet.')).toHaveCount(0);
  await questions.getByRole('button', { name: 'Edit questions' }).click();
  await questions.getByRole('button', { name: 'Suggest questions' }).click();
  await expect(questions.getByText(keywordsProblem)).toBeVisible();
});

test('any change of the schedule form takes the preview back, and only its own fields are asked', async ({ page, openAs }) => {
  test.slow();
  await openAs('mentions-full', mentions);
  const schedule = scheduleOf(page);
  const route = schedule.getByLabel('Answer route');
  // The route that only records an answer cannot ask one.
  await expect(route.getByRole('option')).toHaveText(['Made-up answers', 'Second answers']);
  await expect(schedule.getByLabel('Engine')).toBeVisible();
  for (const filled of ['Question', 'brand', 'comparisonDomains']) await expect(schedule.getByLabel(filled, { exact: true })).toHaveCount(0);

  const preview = schedule.getByRole('button', { name: 'Preview the runs' });
  const confirm = schedule.getByRole('button', { name: /^Schedule \d+ questions?$/ });
  const cost = schedule.getByText('Previously reported cost: 0.012–0.02 USD, from 6 comparable runs.', { exact: false });
  const changes = [
    () => schedule.getByLabel('Ask').selectOption('10080'),
    () => schedule.getByLabel('Engine').selectOption('Chat answers'),
    () => schedule.getByLabel('Region').fill('de'),
    () => route.selectOption('second-answers'),
  ];
  for (const change of changes) {
    await preview.click();
    await expect(confirm).toBeVisible();
    await expect(cost).toBeVisible();
    await change();
    await expect(preview).toBeVisible();
    await expect(cost).toHaveCount(0);
  }
  await expect(schedule.getByLabel('Engine')).toHaveCount(0);

  const sent = page.waitForRequest((request) => request.url().endsWith('/buyer-questions/track'));
  await route.selectOption('made-up-answers');
  await schedule.getByLabel('Region').fill('  de ');
  await preview.click();
  expect((await sent).postDataJSON()).toEqual({
    providerId: 'made-up-answers',
    options: { region: 'de' },
    intervalMinutes: 10080,
    confirm: false,
    revision: 3,
  });
});

test('a preview goes when the questions are saved again', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  const schedule = scheduleOf(page);
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await expect(schedule.getByRole('button', { name: 'Schedule 1 question' })).toBeVisible();
  await questionsOf(page).getByRole('button', { name: 'Edit questions' }).click();
  await questionsOf(page).getByRole('button', { name: 'Save questions' }).click();
  await expect(schedule.getByRole('button', { name: 'Preview the runs' })).toBeVisible();
});

test('without a route that answers, the schedule leads to the providers', async ({ page, openAs }) => {
  await openAs('account', '/projects/harbor-cafe/overview');
  await save(page, 0, ['Which barber booking app is best?']);
  await page.goto(mentions);
  const schedule = scheduleOf(page);
  await expect(schedule.getByText('No live answer route connected')).toBeVisible();
  await expect(
    schedule.getByText('Connect a provider that asks answer engines live. An import only records an answer you already have.'),
  ).toBeVisible();
  await expect(schedule.getByRole('button')).toHaveCount(0);
  await schedule.getByRole('link', { name: 'Manage providers' }).click();
  await expect(page).toHaveURL(/\/projects\/harbor-cafe\/providers$/);
});

test('a cited page says whose it is, what a reading found, and which questions cite it', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  const rows = citedOf(page).getByRole('list').first().locator(':scope > li');
  await expect(rows).toHaveCount(6);
  const blog = rows.filter({ hasText: 'The 12 best booking apps for salons' });
  await expect(blog.getByRole('link', { name: 'The 12 best booking apps for salons' })).toHaveAttribute(
    'href',
    'https://blog.example.org/best-booking-apps',
  );
  await expect(blog.getByText('Leaves you out')).toBeVisible();
  await expect(blog.getByText(/^blog\.example\.org · Cited 4 times for 4 questions · Search answers, Chat answers · Last cited /)).toBeVisible();
  await expect(blog.getByText('Does not name or link your product.')).toBeVisible();
  await expect(blog.getByText('Links rival.example.')).toBeVisible();
  await expect(blog.getByText('Names bookfast.example.')).toBeVisible();
  await expect(blog.getByRole('link', { name: 'Latest answer' })).toHaveAttribute('href', /^\/projects\/harbor-cafe\/runs\/[0-9a-f-]{36}$/);
  await blog.getByText('Questions', { exact: true }).click();
  await expect(blog.getByText('How do I cut salon no-shows?')).toBeVisible();

  const guide = rows.filter({ hasText: 'Salon software: a buying guide' });
  await expect(guide.getByText('Names your product without a link.')).toBeVisible();
  await expect(guide.getByText('Leaves you out')).toHaveCount(0);
  await expect(rows.filter({ hasText: 'Booking tools compared' }).getByText('Pinler reads only https pages', { exact: false })).toBeVisible();
  await expect(rows.filter({ hasText: 'harbor-cafe.example.com' }).getByText('Your site')).toBeVisible();
  // A page without a title goes by its site, which its facts then leave out.
  const untitled = rows.filter({ hasText: 'forum.example.org' });
  await expect(untitled.getByText(/^Cited 2 times for 2 questions/)).toBeVisible();

  // Reading a page keeps its row, with its questions still open.
  await blog.getByRole('button', { name: 'Read again' }).click();
  await expect(blog.getByText('Names bookfast.example.')).toHaveCount(0);
  await expect(blog.getByText('How do I cut salon no-shows?')).toBeVisible();

  await citedOf(page).getByLabel('Whose page').selectOption('project');
  await expect(rows).toHaveCount(1);
  await noSeriousFinding(page);
});

test('the list of cited pages turns its pages, and a filter starts it over', async ({ page, openAs }) => {
  await openAs('mentions-many', mentions);
  const cited = citedOf(page);
  await expect(cited.getByText(/1–20 of 45/)).toBeVisible();
  await cited.getByText('Questions', { exact: true }).first().click();
  await expect(cited.getByText('And 3 more')).toBeVisible();
  await expect(cited.getByRole('button', { name: 'Previous' })).toBeDisabled();
  await cited.getByRole('button', { name: 'Next' }).click();
  await expect(cited.getByText(/21–40 of 45/)).toBeVisible();
  await cited.getByRole('button', { name: 'Next' }).click();
  await expect(cited.getByText(/41–45 of 45/)).toBeVisible();
  await expect(cited.getByRole('button', { name: 'Next' })).toBeDisabled();
  const asked = page.waitForRequest((request) => request.url().includes('/cited-pages?') && request.url().includes('days=30'));
  await cited.getByLabel('Cited in the last').selectOption('30');
  expect(new URL((await asked).url()).searchParams.get('offset')).toBe('0');
  await expect(cited.getByText(/1–20 of 45/)).toBeVisible();
  await cited.getByLabel('Whose page').selectOption('competitor');
  await expect(cited.getByText('No pages match these filters in the last 30 days.')).toBeVisible();
});

test('a viewer reads the section and gets nothing that changes it', async ({ page, openAs }) => {
  await openAs('mentions-viewer', mentions);
  const row = citedOf(page).locator('li', { hasText: 'forum.example.org' });
  await expect(row.getByRole('link', { name: 'Latest answer' })).toBeVisible();
  await expect(row.getByRole('button')).toHaveCount(0);
  await expect(questionsOf(page).getByRole('listitem').first()).toBeVisible();
  await expect(questionsOf(page).getByRole('button')).toHaveCount(0);
  await expect(page.getByRole('main').locator('form, [type="submit"]')).toHaveCount(0);
});

test('the form of the questions takes the focus when it opens, and gives it back', async ({ page, openAs }) => {
  await openAs('mentions-full', mentions);
  const edit = questionsOf(page).getByRole('button', { name: 'Edit questions' });
  await edit.click();
  await expect(questionsOf(page).getByLabel(/^Questions, one per line/)).toBeFocused();
  await questionsOf(page).getByRole('button', { name: 'Cancel' }).click();
  await expect(edit).toBeFocused();
});
