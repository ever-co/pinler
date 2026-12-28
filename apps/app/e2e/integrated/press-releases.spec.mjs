// SPDX-License-Identifier: Apache-2.0
// Waits for spec 029.
import { addresses, keys, expect, test } from '../frame/index.ts';

test('a press release is written, fixed, approved and exported', async ({ page }) => {
  test.setTimeout(90_000);
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  const project = await page.request.post(api, { headers, data: { name: 'Press desk', domain: 'press.example' } });
  expect(project.ok()).toBe(true);
  const { id } = await project.json();
  const profile = await page.request.put(api + '/' + id + '/profile', {
    headers,
    data: {
      name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL from any MCP client.',
      description: 'Pg Bridge is an open-source server for PostgreSQL.', websiteUrl: 'https://press.example',
      pricing: 'open-source', openSource: true, categories: ['databases'],
    },
  });
  expect(profile.ok()).toBe(true);

  await page.goto('/projects/' + id + '/press');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect(page.getByText('No press releases yet')).toBeVisible();
  await page.getByLabel('What do you announce?').selectOption('version');
  await page.getByRole('button', { name: 'Start a release' }).click();

  const approve = page.getByRole('button', { name: 'Approve the release' });
  await expect(page.getByLabel('About the product or company')).toHaveValue('Pg Bridge is an open-source server for PostgreSQL.');
  await expect(page.getByText('To fix: Write a headline.')).toBeVisible();
  await expect(approve).toBeDisabled();

  await page.getByLabel('City').fill('Lyon');
  await page.getByLabel('Release date').fill('2026-12-15');
  await page.getByLabel('Headline').fill('Pg Bridge 2.0 reads replicas');
  await page.getByLabel('Text', { exact: false }).first().fill('Pg Bridge 2.0 is out today.');
  await page.getByRole('button', { name: 'Add a quote' }).click();
  const quote = page.getByRole('group', { name: 'Quote 1' });
  await quote.getByLabel('Their words').fill('We moved every report to a replica in a day.');
  await quote.getByLabel('Speaker').first().fill('Dana Ortiz');
  await quote.getByLabel('Role').fill('CTO, Example Salons');
  await page.getByLabel('Press contact').fill('Marie Laurent');
  await page.getByLabel('Contact e-mail').fill('press@press.example');
  await page.getByRole('button', { name: 'Save the release' }).click();
  await expect(page.getByText('To fix: Confirm that Dana Ortiz agreed to be quoted with these words.')).toBeVisible();
  await expect(approve).toBeDisabled();

  const desktop = page.viewportSize();
  await page.setViewportSize({ width: 375, height: 800 });
  const box = await quote.getByRole('checkbox').boundingBox();
  const label = await quote.locator('label', { has: page.getByRole('checkbox') }).boundingBox();
  expect(label.height).toBeLessThan(60);
  expect(box.y + box.height / 2).toBeCloseTo(label.y + label.height / 2, 0);
  await page.setViewportSize(desktop);
  await quote.getByRole('checkbox').check();
  await page.getByRole('button', { name: 'Save the release' }).click();
  await expect(approve).toBeEnabled();
  await approve.click();
  await expect(page.getByText('You approved this text. Copy it to send it.')).toBeVisible();
  const text = page.locator('pre');
  await expect(text).toContainText('LYON, December 15, 2026: Pg Bridge 2.0 is out today.');
  await page.getByLabel('Format').selectOption('markdown');
  await expect(text).toContainText('# Pg Bridge 2.0 reads replicas');
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download' }).click();
  expect((await download).suggestedFilename()).toBe('press-release-pg-bridge-2-0-reads-replicas.md');

  await page.getByRole('button', { name: 'Archive' }).click();
  await expect(page.getByText('Pg Bridge 2.0 reads replicas is archived.')).toBeVisible();
  await page.getByLabel(/^Show/).selectOption('archived');
  await page.getByRole('button', { name: 'Open Pg Bridge 2.0 reads replicas' }).click();
  await page.getByRole('button', { name: 'Restore' }).click();
  await expect(page.getByText('You approved this text. Copy it to send it.')).toBeVisible();
});
