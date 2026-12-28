// SPDX-License-Identifier: Apache-2.0
// Waits for spec 029.
import { addresses, keys, expect, test } from '../frame/index.ts';

test('a maintainer publishes the listing badge, replaces it and turns it off', async ({ page, browser }) => {
  test.setTimeout(90_000);
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  const project = await page.request.post(api, { headers, data: { name: 'Badge desk', domain: 'badge.example' } });
  expect(project.ok()).toBe(true);
  const { id } = await project.json();
  const profile = await page.request.put(api + '/' + id + '/profile', {
    headers,
    data: {
      name: 'Query Bridge', kind: 'mcp-server', summary: 'Query a database from any MCP client.',
      description: 'An open-source MCP server that answers SQL questions.', websiteUrl: 'https://badge.example',
      pricing: 'open-source', openSource: true, categories: ['databases'],
    },
  });
  expect(profile.ok()).toBe(true);
  const ranked = await page.request.get(api + '/' + id + '/destination-recommendations?limit=1', { headers });
  const [first] = await ranked.json();
  const prepared = await page.request.post(api + '/' + id + '/submissions', { headers, data: { destinationId: first.destination.id } });
  expect(prepared.ok()).toBe(true);

  await page.goto('/projects/' + id + '/submissions');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const badge = page.getByRole('button', { name: 'Badge', exact: true });
  await badge.click();
  await expect(badge).toHaveAttribute('aria-expanded', 'true');
  await page.getByRole('button', { name: 'Turn on the badge' }).click();
  const code = page.getByLabel('Markdown');
  await expect(code).toHaveValue(/\/listed\/plb_[A-Za-z0-9_-]{22}\/badge\.svg\)\]\(/);
  const image = page.getByRole('img', { name: 'Open the public listings page' });
  await expect.poll(() => image.evaluate(node => node.naturalWidth)).toBeGreaterThan(0);
  const [, address] = /\]\(([^()\s]+)\)$/.exec(await code.inputValue());

  const guestContext = await browser.newContext();
  try {
    const guest = await guestContext.newPage();
    await guest.goto(address);
    await expect(guest.getByRole('heading', { name: 'Where Query Bridge is listed' })).toBeVisible();
    await expect(guest.getByText('Not listed on any site yet.')).toBeVisible();
    await expect(guest.getByText(first.destination.name)).toHaveCount(0);

    const firstCode = await code.inputValue();
    await page.getByRole('button', { name: 'Replace the address' }).click();
    await expect(code).not.toHaveValue(firstCode);
    await guest.reload();
    await expect(guest.getByRole('heading', { name: 'This badge is off' })).toBeVisible();

    await page.getByRole('button', { name: 'Turn off the badge' }).click();
    await expect(page.getByRole('button', { name: 'Turn on the badge' })).toBeVisible();
    await expect(code).toHaveCount(0);
  } finally {
    await guestContext.close();
  }
});
