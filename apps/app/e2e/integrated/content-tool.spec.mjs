// SPDX-License-Identifier: Apache-2.0
// Waits for spec 031.
import { addresses, keys, expect, test } from '../frame/index.ts';

const filler = Array.from({ length: 320 }, (_, index) => 'word' + index).join(' ');
const calculator = '<label>Empty chairs a week <input id="c" type="number" value="4"></label> '
  + '<button type="button" id="go">Work it out</button><p id="o"></p>'
  + '<script>go.onclick = () => { o.textContent = "About " + Number(c.value) * 35 * 52 + " a year"; };</script>';

test('adds a mini-tool to an article and runs it in its sandboxed frame', async ({ page }) => {
  test.setTimeout(120_000);
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  const created = await page.request.post(api, { headers, data: { name: 'Slotwise', domain: 'slotwise.example.com' } });
  expect(created.ok()).toBe(true);
  const project = (await created.json()).id;
  const content = api + '/' + project + '/content';
  const added = await page.request.post(content + '/headlines', { headers,
    data: { headlines: [{ headline: 'What salon no-shows cost', keyword: 'salon no-shows' }] } });
  const headline = (await added.json()).inserted[0].id;
  const article = await page.request.post(content + '/headlines/' + headline + '/article', { headers, data: {
    metaDescription: 'What a missed salon appointment costs in a year, and the deposit habits that bring the empty chairs back.',
    markdown: 'Every empty chair costs a slot.\n\n## Deposits\n\n' + filler } });
  expect(article.ok()).toBe(true);

  await page.goto('/projects/' + project + '/content');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const articles = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Articles', exact: true }) });
  const item = articles.locator('article.plan-item', { hasText: 'What salon no-shows cost' });
  await item.getByRole('button', { name: 'Open' }).click();
  await expect(item.getByText('No mini-tool.', { exact: false })).toBeVisible();
  await item.getByRole('button', { name: 'Add a mini-tool' }).click();
  await item.getByLabel(/^Name/).fill('No-show cost calculator');
  await item.getByLabel(/^Height/).fill('90');
  await item.getByLabel(/^Tool in HTML/).fill(calculator);
  await item.getByRole('button', { name: 'Save the tool' }).click();
  await expect(item.getByRole('alert')).toHaveText('Give a height from 120 to 2000 pixels.');
  await item.getByLabel(/^Height/).fill('220');
  await item.getByRole('button', { name: 'Save the tool' }).click();

  await expect(item.getByText('No-show cost calculator · 220 pixels high')).toBeVisible();
  const frame = item.frameLocator('iframe[title="No-show cost calculator"]');
  await frame.getByLabel('Empty chairs a week').fill('3');
  await frame.getByRole('button', { name: 'Work it out' }).click();
  await expect(frame.getByText('About 5460 a year')).toBeVisible();
  await expect(item.locator('iframe[title="No-show cost calculator"]')).toHaveAttribute('sandbox', 'allow-scripts');

  await item.getByRole('button', { name: 'Change the tool' }).click();
  await item.getByLabel(/^Tool in HTML/).fill('<script>fetch("/rates")</script>');
  await item.getByRole('button', { name: 'Save the tool' }).click();
  await expect(item.getByText('To fix: The mini-tool calls the network (fetch), which its frame blocks.', { exact: false }))
    .toBeVisible();
  await expect(item.getByText('The tool runs here once its checks marked to fix are fixed.')).toBeVisible();
  await expect(item.locator('iframe[title="No-show cost calculator"]')).toHaveCount(0);
  await item.getByRole('button', { name: 'Remove the tool' }).click();
  await expect(item.getByRole('button', { name: 'Add a mini-tool' })).toBeVisible();
  await expect(item.locator('iframe[title="No-show cost calculator"]')).toHaveCount(0);
});
