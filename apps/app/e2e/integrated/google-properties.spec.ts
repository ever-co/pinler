// SPDX-License-Identifier: Apache-2.0
// Waits for spec 024.
import { type Page } from '@playwright/test';
import { addresses, keys, expect, test, openPage } from '../frame/index.ts';
import { writeFile } from 'node:fs/promises';

type Source = 'google-analytics' | 'search-console';
const ga: Source = 'google-analytics';
const gsc: Source = 'search-console';
const domain = 'shop.example.test';

async function editor(page: Page, source: Source) {
  const row = page.locator('#provider-' + source);
  if (!(await row.getByRole('button', { name: 'Connect Google account' }).isVisible()))
    await row.locator('summary').click();
  return row;
}

async function selectProperty(page: Page, source: Source, property: string) {
  const row = await editor(page, source);
  const list = row.getByRole('button', { name: 'List accessible properties' });
  await list.click();
  if (source === ga) {
    await expect(row.getByRole('alert')).toContainText('Google rejected this operation');
    await list.click();
  }
  const selector = row.getByRole('combobox', { name: 'Accessible property' });
  await expect(selector.locator('option')).toHaveCount(source === ga ? 3 : 2);
  await selector.selectOption(property);
  await row.getByLabel(/Project domain/).fill(domain);
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(row.getByText('ready', { exact: true })).toBeVisible();
}

async function run(page: Page, projectId: string, source: Source) {
  await page.goto('/projects/' + projectId);
  await openPage(page, 'research');
  await page.getByRole('combobox', { name: 'Provider', exact: true }).selectOption(source);
  await page.getByLabel(/Start date/).fill('2026-01-01');
  await page.getByLabel(/End date/).fill('2026-01-07');
  await page.getByRole('button', { name: 'Run research' }).click();
  await expect(page.getByRole('heading', { name: 'Run evidence' })).toBeVisible();
  const id = new URL(page.url()).pathname.split('/').at(-1);
  const path = '/api/research/projects/' + projectId + '/runs/' + id;
  await expect.poll(async () => (await (await page.request.get(path)).json()).status).toMatch(/^(completed|failed)$/);
  return (await page.request.get(path)).json();
}

test('connects, refreshes, measures and disconnects first-party properties through the signed-in app', async ({
  page
}) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(10_000);
  let mode = 'ok';
  await page.route('https://accounts.google.com/o/oauth2/v2/auth**', async (route) => {
    const url = new URL(route.request().url());
    const params = url.searchParams;
    expect(params.get('code_challenge_method')).toBe('S256');
    expect(params.get('access_type')).toBe('offline');
    const source = params.get('scope')?.split('/').at(-1);
    expect(['analytics.readonly', 'webmasters.readonly']).toContain(source);
    const callback = new URL(params.get('redirect_uri')!);
    expect(callback.href).toBe(`${addresses.web}/oauth/google/callback`);
    callback.searchParams.set('state', params.get('state')!);
    if (mode === 'cancelled') callback.searchParams.set('error', 'access_denied');
    else
      callback.searchParams.set(
        'code',
        [source === 'analytics.readonly' ? 'ga4' : 'gsc', mode, params.get('code_challenge')].join('.')
      );
    await route.fulfill({
      status: 302,
      headers: { location: callback.href }
    });
  });

  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(keys.google);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByLabel('Project name').fill('First-party measurement');
  await page.getByLabel('Site domain').fill(domain);
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page.getByRole('heading', { name: 'No research runs yet' })).toBeVisible();
  const projectId = new URL(page.url()).pathname.split('/')[2]!;
  await page.goto('/providers');

  async function consent(source: Source, attempt: string, status: string) {
    mode = attempt;
    const row = await editor(page, source);
    await row.getByRole('button', { name: 'Connect Google account' }).click();
    await page.waitForURL(url => url.pathname === '/providers' && url.searchParams.get('connection') === status &&
      url.hash === '#provider-' + source);
  }
  await consent(ga, 'cancelled', 'cancelled');
  await expect(page.getByText('Google authorization was cancelled.')).toBeVisible();
  await consent(ga, 'wrong-scope', 'failed');
  await expect(page.getByText('Google authorization failed.', { exact: false })).toBeVisible();
  await consent(ga, 'ok', 'connected');
  await selectProperty(page, ga, '202');
  await consent(gsc, 'ok', 'connected');
  await selectProperty(page, gsc, 'sc-domain:example.test');

  const traffic = await run(page, projectId, ga);
  expect(traffic.status).toBe('completed');
  expect(traffic.observations).toHaveLength(501);
  expect(traffic.observations.at(-1)).toMatchObject({
    kind: 'analytics-sessions',
    label: '/path-501',
    value: 3
  });
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  const panel = page.getByRole('complementary', { name: 'Ever SI' });
  await panel.getByRole('button', { name: 'Start new research' }).click();
  await panel.getByRole('combobox', { name: 'Provider', exact: true }).selectOption(ga);
  await panel.getByLabel(/Start date/).fill('2026-01-01');
  await panel.getByLabel(/End date/).fill('2026-01-07');
  await panel.getByRole('button', { name: 'Estimate run' }).click();
  await expect(panel.getByRole('status')).toContainText('0 metered runs');
  await panel.getByRole('button', { name: 'Confirm research run' }).click();
  const evidenceLink = panel.getByRole('link', { name: 'Open research evidence' });
  const evidencePath = await evidenceLink.getAttribute('href');
  expect(evidencePath).not.toContain(traffic.id);
  await evidenceLink.click();
  await page.waitForURL(url => url.pathname === evidencePath);
  await expect(page.getByRole('heading', { name: '/path-1', exact: true })).toBeVisible();
  const siRunId = new URL(page.url()).pathname.split('/').at(-1);
  const siRun = await (await page.request.get('/api/research/projects/' + projectId + '/runs/' + siRunId)).json();
  expect(siRun).toMatchObject({ providerId: ga, capability: 'traffic', status: 'completed' });
  expect(siRun.observations).toEqual(traffic.observations);
  await writeFile(test.info().outputPath('si-analytics.json'), JSON.stringify({
    provider: siRun.providerId, capability: siRun.capability, run: siRunId,
    status: siRun.status, observationCount: siRun.observations.length,
    finalObservation: siRun.observations.at(-1),
    matchesMainResearchForm: true
  }, null, 2) + '\n');
  const performance = await run(page, projectId, gsc);
  expect(performance.status).toBe('completed');
  expect(performance.observations).toHaveLength(501);
  expect(performance.observations.at(-1)).toMatchObject({
    kind: 'search-clicks',
    label: 'question-501',
    value: 2
  });
  const failed = await run(page, projectId, gsc);
  expect(failed.status).toBe('failed');
  expect(failed.observations).toHaveLength(0);

  await page.goto('/providers');
  const row = await editor(page, gsc);
  await row.getByRole('button', { name: 'List accessible properties' }).click();
  await expect(row.getByRole('alert')).toContainText('Google authorization expired or was revoked');
  await expect(row.getByRole('combobox', { name: 'Accessible property' })).toHaveCount(0);
  await consent(gsc, 'ok', 'connected');
  await expect((await editor(page, gsc)).locator('input[name="siteUrl"]')).toHaveValue('');
  await selectProperty(page, gsc, 'sc-domain:example.test');
  for (const source of [gsc, ga]) {
    const settings = await editor(page, source);
    await settings.getByRole('button', { name: 'Disconnect provider' }).click();
    await settings.getByRole('button', { name: 'Confirm disconnect' }).click();
    await expect(settings.getByText('Disabled for this workspace')).toBeVisible();
    await expect(settings.getByRole('button', { name: 'List accessible properties' })).toHaveCount(0);
    const path = '/api/research/providers/' + source;
    expect((await page.request.get(path + '/properties')).status()).toBe(409);
    const current = await (await page.request.get(path + '/settings')).json();
    expect(current).toMatchObject({
      enabled: false,
      configured: false,
      storedKeys: [],
      values: {}
    });
  }
});
