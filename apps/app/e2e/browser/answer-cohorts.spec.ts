// SPDX-License-Identifier: Apache-2.0
// Waits for spec 027.
import { keys, expect, test } from '../frame/index.ts';

test('recovers a failed cohort query and paginates with the applied dates', async ({ page }) => {
  const id = 'browser-cohort-project';
  await page.route('**/api/research/projects?*', (route) =>
    route.fulfill({ json: [{ id, name: 'Repair guides', domain: 'example.org', market: 'US', language: 'en' }] })
  );
  let fail = true;
  await page.route('**/api/research/projects/' + id + '/answer-cohorts?*', (route) => {
    if (fail) {
      fail = false;
      return route.fulfill({ status: 503, json: { message: 'Service temporarily unavailable' } });
    }
    const params = new URL(route.request().url()).searchParams;
    const offset = Number(params.get('offset'));
    const unmeasured = { positive: 0, known: 0, unknown: 0 };
    const stats = { samples: 1, returned: 0, noAnswer: 1, mention: unmeasured, citation: unmeasured, evidence: [] };
    const groups = Array.from({ length: Math.min(10, 11 - offset) }, (_, index) => ({
      series: String(offset + index),
      prompt: 'Repair question ' + (offset + index + 1),
      providerId: 'recorded',
      model: 'Reader',
      engine: 'Research assistant',
      market: 'US',
      language: 'en',
      method: 'search-surface',
      baseline: stats,
      current: stats,
      comparison: { status: 'comparable', mentionDeltaPp: null, citationDeltaPp: null }
    }));
    return route.fulfill({
      json: {
        projectId: id,
        totalGroups: 11,
        comparableGroups: 11,
        offset,
        limit: 10,
        groups,
        baseline: { ...stats, from: params.get('baselineFrom'), to: params.get('baselineTo') },
        current: { ...stats, from: params.get('currentFrom'), to: params.get('currentTo') }
      }
    });
  });
  await page.goto(
    '/projects/' +
      id +
      '/answer-cohorts?baselineFrom=2025-03-01&baselineTo=2025-03-08&currentFrom=2025-04-01&currentTo=2025-04-08'
  );
  await page.getByLabel('Workspace access key').fill(keys.fixture);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'Service temporarily unavailable' })).toBeVisible();
  await page.getByRole('button', { name: 'Retry comparison' }).click();
  await expect(page.getByRole('heading', { name: 'Repair question 1', exact: true })).toBeVisible();
  await expect(page.getByText('No answers', { exact: true }).first()).toBeVisible();
  await page.getByRole('link', { name: 'Next groups' }).click();
  await expect(page.getByRole('heading', { name: 'Repair question 11', exact: true })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Previous groups' })).toBeVisible();
  await expect(page.getByLabel('current to')).toHaveValue('2025-04-08');
});
