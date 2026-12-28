// SPDX-License-Identifier: Apache-2.0
// Waits for spec 030.
import { addresses, keys, expect, test } from '../frame/index.ts';

const api = `${addresses.api}/v1`;

async function capture(request, headers, project, prompt, citations) {
  const job = await request.post(api + '/projects/' + project + '/runs', { headers, data: {
    providerId: 'answer-evidence', capability: 'answers',
    input: { prompt, engine: 'Recorded engine', answer: 'A captured answer.', comparisonDomains: 'rival.example', citations },
  } });
  expect(job.status()).toBe(202);
  const id = (await job.json()).id;
  await expect.poll(async () => {
    const run = await request.get(api + '/projects/' + project + '/runs/' + id, { headers });
    return (await run.json()).status;
  }).toBe('completed');
}

test('keeps buyer questions, schedules them after a cost preview, and lists the pages answers cite', async ({ page }) => {
  test.setTimeout(120_000);
  const token = keys.mentions;
  const headers = { authorization: 'Bearer ' + token };
  const created = await page.request.post(api + '/projects', { headers,
    data: { name: 'Slotwise', domain: 'slotwise.example.com' } });
  expect(created.ok()).toBe(true);
  const project = (await created.json()).id;
  const profile = await page.request.put(api + '/projects/' + project + '/profile', { headers, data: {
    name: 'Slotwise', kind: 'saas', summary: 'Salon booking.', description: 'Online booking for salons.',
    pricing: 'paid', openSource: false, categories: ['Salon booking'] } });
  expect(profile.ok()).toBe(true);
  const route = await page.request.patch(api + '/providers/brave-answers/settings', { headers,
    data: { credentials: { apiKey: 'local-test-key' } } });
  expect(route.ok()).toBe(true);
  await capture(page.request, headers, project, 'Which salon booking app is best?',
    ['https://blog.example.invalid/best-booking', 'https://rival.example/pricing', 'https://slotwise.example.com/features']);
  await capture(page.request, headers, project, 'How do I cut salon no-shows?', ['https://blog.example.invalid/best-booking']);

  await page.goto('/projects/' + project + '/mentions');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const questions = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Buyer questions' }) });
  await questions.getByLabel(/^Questions, one per line/).fill('Which salon booking app is best?\nHow do I cut salon no-shows?');
  await questions.getByLabel(/^Competitor sites, one per line/).fill('https://www.Rival.example/pricing');
  await questions.getByRole('button', { name: 'Suggest questions' }).click();
  await questions.getByRole('button', { name: 'Add What is the best salon booking software?' }).click();
  await expect(questions.getByText('3 of 50')).toBeVisible();
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('Read against rival.example.')).toBeVisible();
  await expect(questions.getByText('Not asked on a schedule yet.')).toHaveCount(3);

  const schedule = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Ask them on a schedule' }) });
  await expect(schedule.getByLabel('Answer route')).toHaveValue('brave-answers');
  await expect(schedule.getByLabel('Ask')).toHaveValue('20160');
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await expect(schedule.getByText('3 new schedules, about 6 runs every 30 days.')).toBeVisible();
  await schedule.getByRole('button', { name: 'Schedule 3 questions' }).click();
  await expect(schedule.getByText('Scheduled 3 questions.', { exact: false })).toBeVisible();
  await expect(questions.getByText('Brave Answers, every 2 weeks')).toHaveCount(3);

  await questions.getByRole('button', { name: 'Edit questions' }).click();
  await questions.getByLabel(/^Competitor sites, one per line/).fill('rival.example\nbookfast.example');
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('Read against rival.example, bookfast.example.')).toBeVisible();
  await expect(schedule.getByText('Scheduled 3 questions.', { exact: false })).toHaveCount(0);
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await expect(schedule.getByText('3 of them get the current product name and competitors.', { exact: false }))
    .toBeVisible();
  const reread = page.waitForResponse(answer => answer.url().includes('/buyer-questions')
    && answer.request().method() === 'GET');
  await schedule.getByRole('button', { name: 'Update 3 questions' }).click();
  await expect(schedule.getByText('Updated 3 questions with the current product name and competitors.',
    { exact: false })).toBeVisible();
  await reread;

  const reminders = 'Which salon app sends reminders?';
  const listPath = api + '/projects/' + project + '/buyer-questions';
  const current = await (await page.request.get(listPath, { headers })).json();
  const elsewhere = await page.request.put(listPath, { headers, data: { revision: current.revision,
    questions: [...current.questions.map(item => item.question), reminders], competitors: current.competitors } });
  expect(elsewhere.ok()).toBe(true);
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await schedule.getByRole('button', { name: 'Schedule 1 question' }).click();
  await expect(questions.getByText(reminders)).toBeVisible();
  await expect(schedule.getByText('The questions changed since the preview, so nothing was scheduled.',
    { exact: false })).toBeVisible();
  await expect(schedule.getByRole('alert')).toHaveCount(0);
  await schedule.getByRole('button', { name: 'Preview the runs' }).click();
  await expect(schedule.getByText('1 new schedule, about 2 runs every 30 days. 3 questions are already asked on this '
    + 'route.')).toBeVisible();
  await schedule.getByRole('button', { name: 'Schedule 1 question' }).click();
  await expect(schedule.getByText('Scheduled 1 question.', { exact: false })).toBeVisible();

  const cited = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Pages answers cite' }) });
  const blog = cited.locator('li', { hasText: 'blog.example.invalid' });
  await expect(blog.getByText('Cited 2 times for 2 questions', { exact: false })).toBeVisible();
  await expect(cited.getByText('1–3 of 3')).toBeVisible();
  await cited.getByLabel('Whose page').selectOption('competitor');
  await expect(cited.getByText('Competitor · rival.example')).toBeVisible();
  await expect(cited.getByText('1–1 of 1')).toBeVisible();
  await cited.getByLabel('Whose page').selectOption('');
  await blog.getByRole('button', { name: 'Read the page' }).click();
  await expect(blog.getByText('The page could not be read', { exact: false })).toBeVisible();
  await expect(blog.getByRole('button', { name: 'Read again' })).toBeVisible();

  await questions.getByRole('button', { name: 'Edit questions' }).click();
  await questions.getByLabel(/^Questions, one per line/)
    .fill('Which salon booking app is best?\nWhat is the best salon booking software?');
  await expect(questions.getByText('You removed 2 questions that are asked on a schedule. Saving pauses their '
    + 'schedules.')).toBeVisible();
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('Paused 2 schedules of the questions you removed.')).toBeVisible();
  await questions.getByRole('link', { name: 'Resume them under Schedules' }).click();
  await expect(page).toHaveURL(/\/schedules$/);
  await expect(page.getByRole('button', { name: 'Resume' })).toHaveCount(2);
});

test('saves again after the questions changed elsewhere, keeping what was typed', async ({ page }) => {
  test.setTimeout(60_000);
  const token = keys.mentions;
  const headers = { authorization: 'Bearer ' + token };
  const created = await page.request.post(api + '/projects', { headers,
    data: { name: 'Trimwise', domain: 'trimwise.example.com' } });
  expect(created.ok()).toBe(true);
  const project = (await created.json()).id;
  const listPath = api + '/projects/' + project + '/buyer-questions';
  const best = 'Which barber booking app is best?';
  const first = await page.request.put(listPath, { headers, data: { revision: 0, questions: [best], competitors: [] } });
  expect(first.ok()).toBe(true);

  await page.goto('/projects/' + project + '/mentions');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const questions = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Buyer questions' }) });
  await questions.getByRole('button', { name: 'Edit questions' }).click();
  const elsewhere = await page.request.put(listPath, { headers, data: { revision: 1,
    questions: [best, 'How do barbers cut no-shows?'], competitors: [] } });
  expect(elsewhere.ok()).toBe(true);
  const typed = best + '\nWhat does barber software cost?';
  await questions.getByLabel(/^Questions, one per line/).fill(typed);
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByText('These questions changed since you opened them. Save again to keep this list, or '
    + 'cancel to see the saved one.')).toBeVisible();
  await expect(questions.getByLabel(/^Questions, one per line/)).toHaveValue(typed);
  await expect(questions.getByRole('alert')).toHaveCount(0);
  await questions.getByRole('button', { name: 'Save questions' }).click();
  await expect(questions.getByRole('button', { name: 'Edit questions' })).toBeVisible();
  await expect(questions.getByRole('listitem').filter({ hasText: 'What does barber software cost?' })).toHaveCount(1);
  const saved = await (await page.request.get(listPath, { headers })).json();
  expect([saved.revision, saved.questions.map(item => item.question)])
    .toEqual([3, [best, 'What does barber software cost?']]);
});
