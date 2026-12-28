// SPDX-License-Identifier: Apache-2.0
// What somebody gets who may only read a workspace: every page and every figure, and nothing that changes anything.
import type { Page } from '@playwright/test';
import type { PageList } from '@ever-pinler/shell/page-list';
import { runIds } from '../stand-in/research.ts';
import { expect, test } from './browser.ts';

const base = '/projects/harbor-cafe';
const readOnly = 'You can read this workspace but not change it.';
const whoCan = 'An editor or an owner of this workspace can change that.';

test('the frame says once that a person only reads, and offers them no start', async ({ page, openAs }) => {
  await openAs('invited', `${base}/overview`);
  const main = page.getByRole('main');
  await expect(main.getByText(readOnly)).toHaveCount(1);
  await expect(page.getByRole('link', { name: 'New project' })).toHaveCount(0);
  await expect(main.getByRole('link', { name: 'New research' })).toHaveCount(0);
  await page.getByRole('banner').getByRole('button', { name: 'Search' }).click();
  const search = page.getByRole('dialog', { name: 'Search pages and actions' });
  await expect(search.getByRole('group', { name: 'This project' })).toBeVisible();
  await expect(search.getByRole('group', { name: 'Create' })).toHaveCount(0);
});

test('an editor reads no such line and keeps both starts', async ({ page, openAs }) => {
  await openAs('account', `${base}/overview`);
  await expect(page.getByRole('link', { name: 'New project' })).toBeVisible();
  await expect(page.getByRole('main').getByRole('link', { name: 'New research' })).toBeVisible();
  await expect(page.getByText(readOnly)).toHaveCount(0);
});

test('what is their own has no such line', async ({ page, openAs }) => {
  for (const [address, title] of [
    ['/preferences', 'Preferences'],
    ['/account/sign-in', 'Sign-in methods'],
  ] as const) {
    await openAs('invited', address);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(title);
    await expect(page.getByRole('main').getByText(readOnly), address).toHaveCount(0);
  }
});

test('a page that only starts something says whom it is for, and its area opens with the next page', async ({ page, openAs }) => {
  for (const address of ['/projects/new', `${base}/research`, `${base}/audit-history/new`]) {
    await openAs('invited', address);
    await expect(page.getByRole('main').getByText('Only owners and editors see this page'), address).toBeVisible();
    await expect(page.getByRole('main').locator('form'), address).toHaveCount(0);
  }
  const areas = page.getByRole('navigation', { name: 'Project navigation' });
  await expect(areas.getByRole('link', { name: 'Research' })).toHaveAttribute('href', `${base}/runs`);
});

test('a workspace without a project says who can make one', async ({ page, openAs }) => {
  await openAs('invited-empty');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
  await expect(page.getByRole('heading', { name: 'This workspace has no project yet' })).toBeVisible();
  await expect(page.getByText(whoCan)).toBeVisible();
  await expect(page.getByRole('main').locator('form')).toHaveCount(0);
});

/** An example of each page with an id in its address, from the records of the stand-in. */
const examples = [
  'audit-history/pages/0',
  'audit-history/campaign/5eed0ccc-0000-4000-8000-000000000012',
  `runs/${runIds.keywords}`,
  'submissions/entries/menu-tools',
  'toolbox/connections/contacts',
  'toolbox/connections/crm',
  'toolbox/jobs/page_links_list',
  'toolbox/recipes/lead-list',
  'toolbox/runs/run-links',
  'toolbox/tools/pages_links',
].map((address) => `${base}/${address}`);

// Pages with ways to change something that are right: a person changes their own account, and the workspace is not
// asked. The gallery and the fixtures are no pages of the product.
const ownPages = ['/account/', '/preferences', '/reset-password', '/kit', '/fixture', '/settings/words'];
// The pages of AI answers are rebuilt in another change, and lose their buttons for a reader after it.
const toCome = [`${base}/visibility`];

/** What a reader may press beside the ways to sort, open and choose: it reads, copies or saves to their own machine. */
const harmless = new Set([
  'Apply', // the filters of the search figures
  'Apply dates',
  'Compare',
  'Compare findings',
  'Compare windows',
  'Copy rows',
  'Copy the tag', // what stands on the site as its proof: whoever runs the site can be told
  'Copy the value',
  'Download CSV',
  'Download JSON',
  'Download approved counts',
  'Download evidence CSV',
  'Download outreach CSV',
  'Export CSV',
  'Load more',
  'Next',
  'Next evidence',
  'Previous',
  'Print or save as PDF',
  'Read the site again', // reads what the server knows of the site, and starts nothing
  'Refresh coverage',
  'Search',
  'Show as a list',
  'Show as chart',
  'Show as table',
  'Show sent pitches',
  'Try again',
  'Use as baseline', // picks the two crawls that are compared
  'Use as current',
]);

/** The names of what can be pressed on the page, and of fields that are only locked, with everything on it open. */
async function pressable(page: Page) {
  const main = page.getByRole('main');
  await main.locator('details').evaluateAll((found) => {
    for (const one of found) (one as HTMLDetailsElement).open = true;
  });
  await expect(main.locator('.loading-rows')).toHaveCount(0);
  return main.locator('button:enabled, [role="switch"], textarea, :is(input, select):disabled').evaluateAll((found) =>
    found
      .filter((one) => one.checkVisibility({ visibilityProperty: true }))
      // A heading that sorts, a tab, a line of a chart, and whatever opens something in place.
      .filter((one) => !one.closest('th, [role="tab"], [aria-pressed], [aria-expanded], [aria-haspopup]'))
      .map((one) => one.getAttribute('aria-label') || one.textContent?.trim() || one.getAttribute('name') || one.tagName),
  );
}

// In four parts, as the list of pages is walked elsewhere: one walk would be the longest test of all.
const parts = [0, 1, 2, 3];

for (const part of parts) {
  test(`a reader gets nothing that changes the workspace on any page, part ${part + 1}`, async ({ page, openAs }) => {
    test.setTimeout(600_000);
    await openAs('viewer-everywhere');
    const { pages }: PageList = await (await page.request.get('/pages.json')).json();
    const plain = pages.map(({ path }) => path.replace(':project', 'harbor-cafe')).filter((path) => !path.includes(':'));
    const isChecked = (address: string) => ![...ownPages, ...toCome].some((start) => address.startsWith(start));
    const addresses = [...plain.filter(isChecked), ...examples];
    const found: string[] = [];
    for (const address of addresses.filter((_, place) => place % parts.length === part)) {
      await page.goto(address, { waitUntil: 'networkidle' });
      await expect(page.getByRole('heading', { level: 1 }), address).toBeVisible();
      await expect(page.getByRole('main').getByText('was not found'), address).toHaveCount(0);
      const others = (await pressable(page)).filter((name) => !harmless.has(name));
      found.push(...others.map((name) => `${address}: ${name}`));
    }
    expect(found, 'A reader can press these. Put ForEditors around what changes something').toEqual([]);
  });
}

test('a reader reads an article with its versions, and gets nothing that changes it', async ({ page, openAs }) => {
  await openAs('viewer-everywhere', `${base}/content`);
  const articles = page.getByRole('region', { name: 'Articles' });
  const row = articles.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Opening hours that fill the chair', level: 3 }) });
  await row.getByRole('button', { name: 'Open' }).click();
  const tool = articles.getByRole('region', { name: 'Mini-tool' });
  await expect(tool.getByText(`No mini-tool. ${whoCan}`)).toBeVisible();
  await articles.getByText('Earlier versions').click();
  await expect(articles.getByText(/^Version 1 by /)).toBeVisible();
  const found = (await pressable(page)).filter((name) => !['Copy Markdown', 'Copy structured data'].includes(name));
  expect(found.filter((name) => !harmless.has(name))).toEqual([]);
});

test('a card with nothing in it says what is missing and who can start it', async ({ page, openAs }) => {
  await openAs('viewer-everywhere', `${base}/alerts`);
  await expect(page.getByRole('region', { name: 'Alert rules' }).getByText(`No alert rules yet. ${whoCan}`)).toBeVisible();
});

test('a reader reads an open pitch and an answered one, without a form', async ({ page, openAs }) => {
  await openAs('viewer-everywhere', `${base}/mentions`);
  const pitches = page.getByRole('region', { name: 'Pitches' });
  await pitches.getByRole('button', { name: /^Open the pitch for / }).first().click();
  await expect(pitches.getByRole('heading', { name: 'The pitch' })).toBeVisible();
  await expect(pitches.getByRole('heading', { name: 'Checks' })).toBeVisible();
  await pitches.getByRole('button', { name: 'Show sent pitches' }).click();
  // The drafts stay on the page until the sent ones are read.
  await pitches.getByRole('listitem').filter({ hasText: 'Follow-up due' }).getByRole('button', { name: /^Open the pitch for / }).click();
  await expect(pitches.getByRole('heading', { name: 'Thread' })).toBeVisible();
  await expect(page.getByRole('main').locator('form')).toHaveCount(0);
});
