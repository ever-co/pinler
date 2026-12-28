import { test, expect, type Page } from '@playwright/test';

async function fillAnswer(page: Page, citation: string) {
  await page.getByRole('navigation').getByRole('link', { name: 'New research' }).click();
  await page.getByRole('combobox', { name: 'Provider', exact: true }).selectOption('answer-evidence');
  await page.getByLabel('Buyer question').fill('Where is the documentation?');
  await page.getByLabel('Observed answer engine').fill('Recorded test surface');
  await page
    .getByLabel('Captured answer')
    .fill('Example publishes a [documentation guide](' + citation + ') for readers.');
  await page.getByLabel(/Competing domains/).fill('reference.example');
  await page.getByLabel(/Citation URLs/).fill(citation);
  await page.getByLabel(/Brand name to match/).fill('Example');
}

test('records observations, manages a watch and verifies a change using a second answer', async ({ page, browser }) => {
  test.setTimeout(75_000);
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill('wrong-but-long-enough-workspace-access-key');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'This access key was rejected.' })).toBeVisible();
  await page.getByLabel('Workspace access key').fill(process.env.PINLER_BROWSER_FIXTURE_KEY!);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByLabel('Project name').fill('Evidence acceptance');
  await page.getByLabel('Site domain').fill('example.org');
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page.getByRole('heading', { name: 'No research runs yet' })).toBeVisible();
  const projectId = new URL(page.url()).pathname.split('/')[2];
  const assistant = '/api/assistant/' + projectId;
  expect((await page.request.post(assistant, { data: { action: 'visibility' } })).status()).toBe(403);
  const other = await browser.newContext({ baseURL: new URL(page.url()).origin });
  try {
    expect((await other.request.get(assistant)).status()).toBe(401);
    const origin = new URL(page.url()).origin;
    expect(
      (
        await other.request.post('/api/session', {
          headers: { Origin: origin },
          data: { token: process.env.PINLER_BROWSER_SECOND_KEY }
        })
      ).status()
    ).toBe(200);
    expect((await other.request.get(assistant)).status()).toBe(404);
    expect(
      (
        await other.request.post(assistant, {
          headers: { Origin: origin },
          data: { action: 'visibility' }
        })
      ).status()
    ).toBe(404);
  } finally {
    await other.close();
  }
  await fillAnswer(page, 'https://reference.example/guide');
  await expect(page.getByLabel('Schedule recurring research')).toBeDisabled();
  await page.getByRole('button', { name: 'Estimate one run' }).click();
  await expect(page.getByRole('status').filter({ hasText: '0 metered runs per check' })).toBeVisible();
  await page.getByLabel('Save to watchlist').check();
  await page.getByLabel('Watchlist name').fill('Documentation query');
  await page.getByRole('button', { name: 'Save watchlist item' }).click();
  await expect(page.getByRole('heading', { name: 'Documentation query' })).toBeVisible();
  await page.getByRole('button', { name: 'Run now' }).click();
  await expect(page.getByRole('heading', { name: 'Run evidence' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'reference.example', exact: true }).first()).toHaveAttribute(
    'href',
    'https://reference.example/guide',
    { timeout: 15_000 }
  );
  const citationRow = page
    .locator('.observations li')
    .filter({ has: page.getByText('Competing source', { exact: true }) });
  await expect(citationRow.getByText('The answer links to this URL in the passage below.')).toBeVisible();
  await expect(citationRow.locator('blockquote')).toContainText('for readers');
  const firstRun = page.url().split('/').at(-1)!;
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: 'Download evidence CSV' }).click()
  ]);
  expect(download.suggestedFilename()).toBe('research-observations-' + firstRun + '.csv');
  const stream = await download.createReadStream();
  const chunks = [];
  for await (const chunk of stream!) chunks.push(chunk);
  const csv = Buffer.concat(chunks).toString('utf8');
  expect(csv).toContain('"source_url"');
  expect(csv).toContain('https://reference.example/guide');
  await page.getByRole('button', { name: 'Prepare brief' }).click();
  await page.getByText('Read brief', { exact: true }).click();
  await expect(page.getByRole('link', { name: 'reference.example', exact: true }).first()).toHaveAttribute(
    'href',
    'https://reference.example/guide'
  );
  await fillAnswer(page, 'https://example.org/reference');
  await page.getByRole('button', { name: 'Run research' }).click();
  await expect(page.getByRole('link', { name: 'example.org', exact: true }).first()).toHaveAttribute(
    'href',
    'https://example.org/reference',
    { timeout: 15_000 }
  );
  const followUp = page.url().split('/').at(-1)!;
  await page.getByText('Compare with an earlier run', { exact: true }).click();
  await page.getByRole('combobox', { name: 'Baseline', exact: true }).selectOption(firstRun);
  await expect(page.getByRole('columnheader', { name: 'Changed observation' })).toBeVisible();
  await page.getByRole('button', { name: 'Prepare brief' }).click();
  await expect(page).toHaveURL(/\/briefs#brief-/);
  const briefs = await (await page.request.get('/api/research/projects/' + projectId + '/briefs')).json();
  const secondBrief = briefs.find((brief: { runId: string }) => brief.runId === followUp);
  expect(secondBrief).toBeDefined();
  const permalink = '/projects/' + projectId + '/briefs#brief-' + secondBrief.id;
  await expect(page).toHaveURL(permalink);
  await page.reload();
  await expect(page).toHaveURL(permalink);
  const saved = page.locator('#brief-' + secondBrief.id);
  await saved.getByText('Read brief', { exact: true }).click();
  await expect(saved.getByRole('link', {name: 'Source run'})).toHaveAttribute('href', new RegExp(followUp + '$'));
  await page.getByRole('navigation').getByRole('link', { name: 'Action plan' }).click();
  await page.getByRole('button', { name: 'Update action' }).click();
  const form = page.locator('form.action-form');
  await form.getByRole('combobox', { name: 'Status', exact: true }).selectOption('verified');
  await form.getByRole('combobox', { name: 'Verification run', exact: true }).selectOption(followUp);
  await form.getByLabel('Owner').fill('Site owner');
  await form.getByRole('button', { name: 'Save action' }).click();
  await expect(page.getByRole('link', { name: 'Verification run', exact: true })).toHaveAttribute(
    'href',
    new RegExp(followUp + '$')
  );
  await page.getByRole('navigation').getByRole('link', { name: 'Overview' }).click();
  const row = page.getByRole('row').filter({ hasText: 'Recorded test surface' });
  await expect(row).toContainText('2 / 2');
  await expect(row).toContainText('1 / 2');
  await expect(page.getByRole('heading', { name: 'Cited domains' })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('dashboard-desktop.png'), fullPage: true });
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await expect(chat.getByText(/No workspace model configured/)).toBeVisible();
  await chat.getByRole('button', { name: 'Summarize visibility' }).click();
  await expect(chat.getByText(/cited in 1 of 2 samples/)).toBeVisible();
  await chat.getByLabel('Find text in recent evidence').fill('reference.example');
  await chat.getByRole('button', { name: 'Find evidence' }).click();
  await expect(chat.getByRole('link', { name: /reference.example/ }).first()).toHaveAttribute(
    'href',
    new RegExp(firstRun)
  );
  await chat.getByRole('button', { name: 'Show recent research' }).click();
  await chat
    .getByRole('button', { name: /Prepare brief ·/ })
    .first()
    .click();
  await expect(chat.getByRole('link', { name: 'Open prepared brief' })).toBeVisible();
  await chat.getByRole('button', { name: 'Show saved checks' }).click();
  await chat.getByRole('button', { name: 'Run Documentation query' }).click();
  await expect(chat.getByText(/may consume provider credits/)).toBeVisible();
  await chat.getByRole('button', { name: 'Confirm run' }).click();
  await expect(chat.getByRole('link', { name: 'Open research run' })).toBeVisible();
  await chat.getByRole('button', { name: 'Place on right' }).click();
  await expect(chat.getByRole('button', { name: 'Place on right' })).toHaveAttribute('aria-pressed', 'true');
  await chat.getByRole('button', { name: 'Expand panel' }).click();
  await expect(page.locator('#content')).not.toBeVisible();
  await page.screenshot({ path: test.info().outputPath('assistant-full.png'), fullPage: true });
  await chat.getByRole('button', { name: 'Close Ever SI' }).click();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Cited domains' })).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.screenshot({ path: test.info().outputPath('dashboard-mobile.png'), fullPage: true });
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  await expect(chat.getByRole('button', { name: 'Close Ever SI' })).toBeVisible();
  await expect(page.locator('#content')).not.toBeVisible();
  await chat.getByRole('button', { name: 'Close Ever SI' }).click();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.getByRole('combobox', { name: 'View', exact: true }).selectOption('providers');
  await expect(page.getByText(/Metered runs ·/)).toBeVisible();
});
