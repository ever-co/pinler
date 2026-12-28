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

test('finds prospects in cited pages, skips and imports them, and keeps the targeting', async ({ page }) => {
  test.setTimeout(120_000);
  const token = keys.mentions;
  const headers = { authorization: 'Bearer ' + token };
  const created = await page.request.post(api + '/projects', { headers,
    data: { name: 'Bookwise', domain: 'bookwise.example.com' } });
  expect(created.ok()).toBe(true);
  const project = (await created.json()).id;
  const competitors = await page.request.put(api + '/projects/' + project + '/buyer-questions', { headers,
    data: { revision: 0, questions: [], competitors: ['rival.example'] } });
  expect(competitors.ok()).toBe(true);
  await capture(page.request, headers, project, 'Which salon booking app is best?',
    ['https://blog.example.invalid/best-booking', 'https://rival.example/pricing', 'https://bookwise.example.com/features']);
  await capture(page.request, headers, project, 'How do I cut salon no-shows?',
    ['https://blog.example.invalid/best-booking', 'https://news.example.invalid/salons']);

  await page.goto('/projects/' + project + '/mentions');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const panel = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Prospects', exact: true }) });
  await expect(panel.getByText('No prospects yet')).toBeVisible();
  await panel.getByRole('button', { name: 'Find prospects' }).click();
  await expect(panel.getByText('Found 2 new prospects.')).toBeVisible();
  await expect(panel.getByText('1–2 of 2')).toBeVisible();

  const blog = panel.locator('li', { hasText: 'blog.example.invalid/best-booking' }).first();
  await expect(blog.getByText('Answers cite it for 2 buyer questions')).toBeVisible();
  await blog.getByRole('button', { name: 'Shortlist' }).click();
  await expect(blog.getByText('Read the page first, so Pinler knows it is live and does not link you yet.')).toBeVisible();

  const news = panel.locator('li', { hasText: 'news.example.invalid/salons' }).first();
  await news.getByRole('button', { name: 'Skip' }).click();
  await news.getByLabel('Why skip it').fill('Not about salons');
  await news.getByRole('button', { name: 'Skip it' }).click();
  await expect(panel.getByText('Skipped news.example.invalid/salons. It is under Skipped now.')).toBeVisible();
  await expect(panel.getByText('1–1 of 1')).toBeVisible();
  await panel.getByLabel('Show').selectOption('skipped');
  await expect(panel.getByText('Skipped: Not about salons')).toBeVisible();
  await panel.getByRole('button', { name: 'Reopen' }).click();
  await expect(panel.getByText('No skipped prospects match.')).toBeVisible();
  await panel.getByLabel('Show').selectOption('open');

  await panel.getByText('Import addresses').click();
  await panel.getByLabel(/^Page addresses or sites, one per line/).fill('http://old.example.invalid/list\nnot an address');
  await panel.getByLabel('Where they come from (optional)').fill('A newsletter list');
  await panel.getByRole('button', { name: 'Import', exact: true }).click();
  await expect(panel.getByText('Added 1 prospect. Refused 1 line:')).toBeVisible();
  await expect(panel.getByText('not an address: Not a web address.')).toBeVisible();
  const old = panel.locator('li', { hasText: 'old.example.invalid/list' }).first();
  await expect(old.getByText('A newsletter list', { exact: true })).toBeVisible();
  await old.getByRole('button', { name: 'Read the page' }).click();
  await expect(old.getByRole('link', { name: 'old.example.invalid/list' })).toHaveAttribute('href',
    'https://old.example.invalid/list');
  await expect(old.getByText('The page could not be read: its site refused, took too long or sent something other than a '
    + 'web page.')).toBeVisible();
  await expect(old.getByRole('button', { name: 'Read again' })).toBeVisible();

  await panel.getByText('Targeting', { exact: true }).click();
  await panel.getByRole('checkbox', { name: 'Ranks as a list' }).check();
  await panel.getByLabel('Languages to keep').fill('en, FR');
  await panel.getByRole('button', { name: 'Save targeting' }).click();
  await expect(panel.getByText('Targeting saved.')).toBeVisible();
  await panel.getByLabel('Sites never to approach, one per line').fill('example.invalid');
  await panel.getByRole('button', { name: 'Block', exact: true }).click();
  await expect(panel.getByText('Skipped 3 prospects on the blocked sites.')).toBeVisible();
  await expect(panel.getByText('No open prospects match.')).toBeVisible();
  await panel.getByRole('button', { name: 'Unblock example.invalid' }).click();
  await expect(panel.getByText('No site is blocked.')).toBeVisible();
  await expect(panel.getByLabel('Languages to keep')).toHaveValue('en, FR');
});
