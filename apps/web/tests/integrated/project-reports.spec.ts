import { test, expect } from '@playwright/test';

test('an analyst follows a verified topic gap to the exact saved competing citation', async ({ page }) => {
  test.setTimeout(75000);
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(process.env.PINLER_BROWSER_REPORT_KEY!);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByLabel('Project name').fill('Topic evidence');
  await page.getByLabel('Site domain').fill('example.org');
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page.getByRole('heading', { name: 'No research runs yet' })).toBeVisible();
  const { origin, pathname } = new URL(page.url());
  const project = pathname.split('/')[2];
  const runs = '/api/research/projects/' + project + '/runs';
  const captured = { prompt: 'Which guide explains fitting a touring bicycle?', engine: 'Recorded surface', answer: 'A captured answer.',
    comparisonDomains: 'rival.example', citations: ['https://rival.example/touring'] };
  for (const input of [captured, captured, { ...captured, citations: undefined }]) {
    const queued = await page.request.post(runs, { headers: { Origin: origin }, data: {
      providerId: 'answer-evidence', capability: 'answers', input } });
    expect(queued.status()).toBe(202);
    const { id } = await queued.json();
    await expect.poll(async () => (await (await page.request.get(runs + '/' + id)).json()).status).toBe('completed');
  }
  await page.getByRole('navigation').getByRole('link', { name: 'Reports', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Answer topic gaps' })).toBeVisible();
  const group = page.getByRole('article').filter({ has: page.getByRole('heading', { name: captured.prompt }) });
  await expect(group.getByText('1 eligible sample', { exact: true })).toBeVisible();
  await page.getByText('Coverage across observed questions', { exact: true }).click();
  await expect(page.getByText('Missing source list', { exact: true }).locator('..').locator('dd')).toHaveText('1');
  await page.screenshot({ path: test.info().outputPath('report-topics.png'), fullPage: true });
  const picker = page.getByRole('combobox', { name: 'Report', exact: true });
  await picker.selectOption('source-availability');
  await expect(page.getByRole('heading', { name: 'Source availability' })).toBeVisible();
  await expect(group.getByText('Recorded surface · 1 eligible sample')).toBeVisible();
  await expect(group.getByRole('link', { name: /Citation from/ })).toHaveCount(0);
  await picker.selectOption('answer-topic-gaps');
  await page.setViewportSize({width: 390, height: 844});
  await expect(group.getByRole('link', { name: 'Citation from rival.example' })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.screenshot({ path: test.info().outputPath('report-topics-mobile.png'), fullPage: true });
  await group.getByRole('link', { name: 'Citation from rival.example' }).click();
  await expect(page.locator('li:focus')).toContainText('Competing source');
  expect(new URL(page.url()).hash).toMatch(/^#run-[a-f0-9-]+-observation-2$/);
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await chat.getByRole('button', { name: 'Find buyer questions with citation gaps' }).click();
  await expect(chat.getByRole('log')).toContainText('1 qualifying sample');
  await expect(chat.getByRole('log')).toContainText('Samples with no source list · 1');
  await expect(chat.getByRole('link', { name: /touring bicycle.*rival.example/ })).toHaveAttribute('href', /-observation-2$/);
  await chat.getByRole('button', { name: 'Review recent site audits' }).click();
  await expect(chat.getByRole('log')).toContainText('This project has no saved site audits.');
  await expect(chat.getByRole('link', { name: 'Open site audit history' })).toHaveAttribute('href', /\/audit-history$/);
});
