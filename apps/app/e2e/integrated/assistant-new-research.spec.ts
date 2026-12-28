// SPDX-License-Identifier: Apache-2.0
// Waits for spec 024.
import { addresses, expect, expectSignedIn, keys as accessKeys, test } from '../frame/index.ts';
import { writeFile } from 'node:fs/promises';

interface Provider {
  id: string;
  configured: boolean;
  capabilities: string[];
  operations?: Record<string, { fields: { name: string; type: string; required?: boolean }[] }>;
}
interface Run {
  id: string;
  providerId: string;
  capability: string;
  status: string;
}

test('SI estimates and confirms new registry operations, recovers a lost response and opens project evidence', async ({
  page
}) => {
  test.setTimeout(90_000);
  const token = accessKeys.assistant;
  const headers = { Authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1`;
  const project = await (
    await page.request.post(api + '/projects', {
      headers,
      data: { name: 'Publisher research', domain: 'publisher.example' }
    })
  ).json();
  const projectApi = api + '/projects/' + project.id;
  const rows = async (resource: string) =>
    (await page.request.get(projectApi + '/' + resource, { headers })).json();
  const providers: Provider[] = await (await page.request.get(api + '/providers', { headers })).json();
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expectSignedIn(page);
  await page.goto('/projects/' + project.id + '/overview');
  const open = page.getByRole('button', { name: 'Ever SI', exact: true });
  await open.click();
  const panel = page.getByRole('complementary', { name: 'Ever SI' });
  await panel.getByRole('button', { name: 'Start new research' }).click();
  const draft = panel.locator('.assistant-research').last();
  const picker = draft.getByRole('combobox', { name: 'Provider', exact: true });
  const operations = draft.getByRole('combobox', { name: 'Operation', exact: true });
  expect(await rows('watchlist')).toEqual([]);
  let checkedOperations = 0;
  for (const provider of providers) {
    const option = picker.locator('option[value="' + provider.id + '"]');
    if (!provider.configured) {
      await expect(option).toBeDisabled();
      continue;
    }
    await picker.selectOption(provider.id);
    expect(
      await operations
        .locator('option')
        .evaluateAll((nodes) => nodes.map((o) => (o as HTMLOptionElement).value))
    ).toEqual(provider.capabilities);
    for (const [name, operation] of Object.entries(provider.operations ?? {})) {
      await operations.selectOption(name);
      const rendered = await draft.locator('form [name]').evaluateAll((nodes) =>
        nodes.map((node) => {
          const control = node as HTMLInputElement;
          return {
            name: control.name,
            type: control.tagName === 'INPUT' ? control.type : control.tagName.toLowerCase(),
            required: control.required
          };
        })
      );
      expect(rendered).toEqual(
        operation.fields.map((field) => ({ name: field.name, type: field.type, required: !!field.required }))
      );
      checkedOperations++;
    }
  }
  expect(checkedOperations).toBeGreaterThan(3);
  await picker.selectOption('page-audit');
  await draft
    .getByLabel(/HTML snapshot/)
    .fill('<title>Original publisher audit</title><h1>Office hours</h1>');
  await draft.getByRole('button', { name: 'Estimate run' }).click();
  await expect(draft.getByRole('status')).toContainText('0 metered runs');
  expect(await rows('runs')).toEqual([]);
  await draft.getByRole('button', { name: 'Confirm research run' }).click();
  await panel.getByRole('link', { name: 'Open research evidence' }).click();
  await expect(page.getByText('Original publisher audit', { exact: true })).toBeVisible();
  await open.click();
  await panel.getByRole('button', { name: 'Start new research' }).click();
  await picker.selectOption('metered-sample');
  await draft.getByLabel('Number of samples').fill('3');
  await draft.getByLabel('Research term').fill('Publisher sample');
  await draft.getByRole('button', { name: 'Estimate run' }).click();
  await expect(draft.getByRole('status')).toContainText('3 supplier calls');
  await draft.getByRole('button', { name: 'Edit inputs' }).click();
  await expect(draft.getByLabel('Research term')).toHaveValue('Publisher sample');
  await draft.getByLabel('Number of samples').fill('2');
  await draft.getByRole('button', { name: 'Estimate run' }).click();
  await expect(draft.getByRole('status')).toContainText('2 supplier calls');
  await expect(draft.getByRole('status')).toContainText('No comparable cost data');
  await expect(draft.getByRole('heading', { level: 4 })).toBeFocused();
  await draft.getByText('Review inputs').click();
  await expect(draft.locator('dl div').filter({ hasText: 'Number of samples' }).locator('dd')).toHaveText(
    '2'
  );
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.screenshot({ path: test.info().outputPath('si-estimate-mobile.png') });
  expect(await rows('runs')).toHaveLength(1);
  expect((await (await page.request.get(api + '/usage', { headers })).json()).reservedUnits).toBe(0);
  const keys: string[] = [];
  await page.route('**/api/research/projects/*/runs', async (route) => {
    if (route.request().method() !== 'POST') return route.continue();
    keys.push(route.request().headers()['idempotency-key'] ?? '');
    if (keys.length === 1) {
      expect((await route.fetch()).status()).toBe(202);
      await route.abort();
    } else await route.continue();
  });
  await draft.getByRole('button', { name: 'Confirm research run' }).click();
  await expect(draft.getByRole('alert')).toBeVisible();
  await panel.getByRole('button', { name: 'Close Ever SI' }).click();
  await open.click();
  await draft.getByRole('button', { name: 'Confirm research run' }).click();
  await panel.getByRole('link', { name: 'Open research evidence' }).last().click();
  await expect(page.getByRole('heading', { name: 'Publisher sample' })).toBeVisible();
  await page.setViewportSize({ width: 1200, height: 820 });
  await page.getByRole('heading', { name: 'Publisher sample' }).scrollIntoViewIfNeeded();
  await page.screenshot({ path: test.info().outputPath('si-run-evidence.png') });
  expect(keys).toHaveLength(2);
  expect(keys[1]).toBe(keys[0]);
  expect(await rows('runs')).toHaveLength(2);
  expect(await rows('watchlist')).toEqual([]);
  expect((await (await page.request.get(api + '/usage', { headers })).json()).reservedUnits).toBe(2);
  const foreignStatuses: Record<string, number> = {};
  for (const path of ['estimates', 'runs']) {
    const foreign = await page.request.post(projectApi + '/' + path, {
      headers: { Authorization: 'Bearer ' + accessKeys.second },
      data: {
        providerId: 'metered-sample',
        capability: 'measure',
        input: { samples: 1, term: 'Publisher sample' }
      }
    });
    expect(foreign.status()).toBe(404);
    foreignStatuses[path] = foreign.status();
  }
  await open.click();
  await panel.getByRole('button', { name: 'Start new research' }).click();
  await picker.selectOption('metered-sample');
  await draft.getByLabel('Number of samples').fill('3');
  await draft.getByLabel('Research term').fill('Over budget');
  await draft.getByRole('button', { name: 'Estimate run' }).click();
  await expect(draft.getByRole('status')).toContainText('3 supplier calls');
  await draft.getByRole('button', { name: 'Confirm research run' }).click();
  await panel.getByRole('link', { name: 'Open research evidence' }).last().click();
  await expect(page.getByText(/monthly metered-run limit has been reached/i)).toBeVisible();
  const runs: Run[] = await rows('runs');
  const usage = await (await page.request.get(api + '/usage', { headers })).json();
  expect(runs.filter((run) => run.status === 'completed')).toHaveLength(2);
  expect(runs.filter((run) => run.status === 'failed')).toHaveLength(1);
  expect(usage.reservedUnits).toBe(2);
  await writeFile(test.info().outputPath('si-acceptance.json'), JSON.stringify({
    providers: providers.map(({ id, configured, capabilities }) => ({ id, configured, capabilities })),
    configuredOperationsInspected: checkedOperations,
    runs: runs.map(({ id, providerId, capability, status }) => ({ id, providerId, capability, status })),
    watchCount: (await rows('watchlist')).length,
    foreignWorkspaceResponses: foreignStatuses,
    sameKeyOnLostResponseReplay: keys[0] === keys[1],
    usage
  }, null, 2) + '\n');
});
