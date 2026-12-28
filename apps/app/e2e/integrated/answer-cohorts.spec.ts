// SPDX-License-Identifier: Apache-2.0
// Waits for spec 027.
import { addresses, keys, expect, test, expectOpenPage } from '../frame/index.ts';

test('compares captured answers across windows and opens the underlying research', async ({ page, browser }) => {
  test.setTimeout(90_000);
  const token = keys.second;
  const baseURL = `${addresses.api}/v1/projects`;
  const headers = { Authorization: 'Bearer ' + token };
  const project = await page.request.post(baseURL, {
    headers,
    data: { name: 'Buyer questions', domain: 'example.org', market: 'US', language: 'en' }
  });
  expect(project.ok()).toBe(true);
  const { id } = await project.json();
  const projectPath = '/projects/' + id;
  const prompt = 'Which supplier publishes a repair guide?';

  async function capture(observedAt: string, answer: string, model?: string, citations?: string[]) {
    const response = await page.request.post(baseURL + '/' + id + '/runs', {
      headers,
      data: {
        providerId: 'answer-evidence',
        capability: 'answers',
        input: {
          prompt,
          engine: 'Recorded assistant',
          brand: 'Atlas',
          model,
          observedAt,
          answer,
          citations
        }
      }
    });
    expect(response.status()).toBe(202);
    const { id: runId } = await response.json();
    await expect
      .poll(async () => {
        const run = await page.request.get(baseURL + '/' + id + '/runs/' + runId, { headers });
        return (await run.json()).status;
      })
      .toBe('completed');
    return runId;
  }

  const baselineRun = await capture('2025-01-03T12:00:00Z', 'Check the supplier handbook.', 'Reader 1', []);
  for (const day of ['04', '05', '06', '07', '08']) {
    await capture('2025-01-' + day + 'T12:00:00Z', 'Consult the supplier handbook.', 'Reader 1', []);
  }
  await capture('2025-02-03T12:00:00Z', 'Atlas publishes the guide.', 'Reader 1', ['https://example.org/guide']);
  await capture('2025-02-05T12:00:00Z', 'Atlas publishes a handbook.', 'Reader 1');
  await capture('2025-01-04T12:00:00Z', 'A supplier publishes a handbook.');
  await capture('2025-02-04T12:00:00Z', 'A supplier publishes a different handbook.');

  await page.goto(projectPath + '/overview');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByRole('link', { name: 'Answer comparisons' }).click();
  await expect(page.getByRole('heading', { name: 'No answer samples in either window' })).toBeVisible();
  for (const [label, date] of [
    ['baseline from', '2025-01-01'],
    ['baseline to', '2025-01-31'],
    ['current from', '2025-01-31'],
    ['current to', '2025-02-28']
  ] as const)
    await page.getByLabel(label, { exact: true }).fill(date);
  await page.getByRole('button', { name: 'Compare windows' }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'baseline must end before' })).toBeVisible();
  await page.getByLabel('current from', { exact: true }).fill('2025-02-01');
  await page.getByRole('button', { name: 'Compare windows' }).click();
  await expect(page.getByText('1 of 2', { exact: true })).toBeVisible();
  const origin = new URL(page.url()).origin;
  const other = await browser.newContext({ baseURL: origin });
  try {
    const reportUrl = '/api/research' + projectPath + '/answer-cohorts' + new URL(page.url()).search;
    expect((await other.request.get(reportUrl)).status()).toBe(401);
    await other.request.post('/api/session', {
      headers: { origin },
      data: { token: keys.fixture }
    });
    expect((await other.request.get(reportUrl)).status()).toBe(404);
  } finally {
    await other.close();
  }
  const pair = page.getByRole('article').filter({ hasText: 'Reader 1' });
  await expect(pair.getByText('Comparable', { exact: true })).toBeVisible();
  await expect(pair.getByRole('row', { name: /Brand mentioned/ })).toContainText('2 / 2');
  const cited = pair.getByRole('row', { name: /Site cited/ });
  await expect(cited).toContainText('1 / 1');
  await expect(cited).toContainText('1 unknown');
  await expect(cited).toContainText('+100 pp');
  const historical = page.getByRole('article').filter({ hasText: 'Incomplete settings' });
  await expect(historical.getByRole('row', { name: /Site cited/ })).toContainText('Unknown');
  await pair.getByText('Run evidence', { exact: true }).click();
  await pair.getByRole('button', { name: 'Older evidence' }).click();
  await expect(pair.getByText('Page 2 of 2')).toBeVisible();
  await expect(pair.getByText('No more samples in this window')).toBeVisible();
  const evidence = pair.getByRole('link', { name: new RegExp(baselineRun.slice(0, 8)) });
  await expect(evidence).toHaveAttribute('href', projectPath + '/runs/' + baselineRun);
  await page.screenshot({ path: test.info().outputPath('answer-cohorts-desktop.png'), fullPage: true });
  await evidence.click();
  await expect(page.getByRole('heading', { name: 'Run evidence' })).toBeVisible();
  await page.goBack();
  await expect(page.getByLabel('baseline from')).toHaveValue('2025-01-01');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await expectOpenPage(page, 'answer-cohorts');
  await expect(pair.getByText('Comparable', { exact: true })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('answer-cohorts-mobile.png'), fullPage: true });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  await page.getByLabel('current from').fill('2025-03-01');
  await page.getByLabel('current to').fill('2025-03-31');
  await page.getByRole('button', { name: 'Compare windows' }).click();
  await expect(page.getByText(/No comparable prompt groups/)).toBeVisible();
  await expect(page.getByText('Baseline only', { exact: true }).first()).toBeVisible();
  await expect(page.getByText('No samples', { exact: true }).first()).toBeVisible();
});
