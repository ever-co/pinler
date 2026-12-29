// SPDX-License-Identifier: Apache-2.0
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const search = '/projects/harbor-cafe/site-data';

// The last 28 days run up to yesterday, so the day of the stand-in is fixed.
test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

// The row as it was while the feature drew it: its names, where they lead and their order.
const tabs = [
  ['Search performance', search],
  ['What to do next', `${search}/next`],
  ['Indexing', `${search}/indexing`],
  ['Visits', `${search}/visits`],
  ['Social', `${search}/social`],
  ['Sources', `${search}/sources`],
] as const;

test('one row leads to the six pages and marks the open one', async ({ page, openAs }) => {
  await openAs('site-data', search);
  const row = page.getByRole('main').getByRole('navigation').filter({ hasText: 'Indexing' });
  const links = row.getByRole('link');
  for (const [name, address] of tabs) {
    await row.getByRole('link', { name, exact: true }).click();
    await expect(page).toHaveURL(address);
    await expect(row.locator('[aria-current="page"]')).toHaveText([name]);
    await expect(links).toHaveText(tabs.map(([label]) => label));
    for (const [place, [, href]] of tabs.entries()) await expect(links.nth(place)).toHaveAttribute('href', href);
  }
});

test('search performance shows the totals against the days before, a trend that hatches the days not read, and the rows of a group', async ({ page, openAs }) => {
  await openAs('site-data', search);
  const totals = page.getByRole('region', { name: 'Totals of the period' });
  await expect(totals.getByText('Clicks', { exact: true })).toBeVisible();
  await expect(totals.getByText(/on the days before$/).first()).toBeVisible();
  const trend = page.getByRole('slider', { name: 'Clicks by day' });
  await expect(trend).toHaveAttribute('aria-valuetext', /^Dec 19, 2026\. This period /);
  await expect(page.getByText('28 days, 2 not read yet, hatched, 1 cut at the row limit of the source, 3 the source may still change')).toBeVisible();
  await expect(page.getByText('Nov 22, 2026 to Dec 19, 2026, from Google Search Console')).toBeVisible();
  const rows = page.getByRole('table', { name: 'Search rows' });
  await expect(rows.locator('tbody tr')).toHaveCount(10);
  await expect(rows.locator('tbody tr').first()).toContainText('harbor cafe');
  await expect(page.getByText('Brand queries')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Queries the source keeps to itself' })).toBeVisible();
  await noSeriousFinding(page);

  await page.getByRole('searchbox', { name: 'Text of the query' }).fill('brunch');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/query=brunch/);
  await expect(rows.locator('tbody tr')).toHaveCount(2);
  await page.getByLabel('Measure').selectOption('Position');
  await expect(page.getByRole('slider', { name: 'Position by day' })).toBeVisible();
  await page.getByLabel('Group by').selectOption('Page');
  await expect(page).toHaveURL(/group=page/);
  await expect(rows.locator('tbody tr')).toHaveCount(4);
  await expect(rows).toContainText('/menu/brunch');
  await page.getByRole('combobox', { name: /^Period/ }).selectOption('Last 7 days');
  await expect(page.getByText(/^7 days, 2 not read yet/)).toBeVisible();
});

test('on a phone the figures stand on the first screen, and the filters below the period unfold', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await openAs('site-data', search);
  const totals = page.getByRole('region', { name: 'Totals of the period' });
  await expect(totals.getByText('Clicks', { exact: true })).toBeInViewport();
  const device = page.getByRole('combobox', { name: /^Device/ });
  await expect(device).toBeHidden();
  await page.getByRole('button', { name: 'More filters', exact: true }).click();
  await device.selectOption('Mobile');
  await expect(page).toHaveURL(/device=mobile/);
  await noSeriousFinding(page);
  await page.getByRole('button', { name: 'Fewer filters' }).click();
  await expect(device).toBeHidden();
  const more = page.getByRole('button', { name: 'More filters, 1 set' });
  await expect(more).toHaveAttribute('aria-expanded', 'false');

  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(device).toHaveValue('mobile');
  await expect(device).toBeVisible();
  await expect(more).toBeHidden();
});

test('what to do next has a tab for the winners and losers and one for each kind, each with its rule and advice', async ({ page, openAs }) => {
  await openAs('site-data', `${search}/next`);
  const movers = page.getByRole('table', { name: 'Winners and losers' });
  await expect(movers.locator('tbody tr')).toHaveCount(4);
  await expect(movers.getByRole('row', { name: /oyster brunch near me/ })).toContainText('The position changed');
  await expect(movers.getByRole('row', { name: /cold brew recipe/ })).toContainText('Another page took the query');
  await page.getByLabel('Group by').selectOption('Page');
  await expect(movers.locator('tbody tr')).toHaveCount(2);
  await page.getByRole('tab', { name: /^Almost on the first page \(2\)$/ }).click();
  await expect(page.getByText(/^Queries at positions 4 to 20 with at least 50 impressions/)).toBeVisible();
  await expect(page.getByText('Improve the page that ranks for this query.')).toBeVisible();
  await expect(page.getByRole('table', { name: 'Almost on the first page' }).locator('tbody tr')).toHaveCount(2);
  await page.getByRole('tab', { name: /^Two pages on one query \(1\)$/ }).click();
  await expect(page.getByRole('table', { name: 'Two pages on one query' })).toContainText(/\/blog\/cold-brew \(3100\)/);
  await noSeriousFinding(page);
});

test('rows of a kind go to the action plan, to tracking or to the content plan, which names what it skipped', async ({ page, openAs }) => {
  await openAs('site-data', `${search}/next`);
  await page.getByRole('tab', { name: /^Almost on the first page \(2\)$/ }).click();
  const almost = page.getByRole('table', { name: 'Almost on the first page' });
  await almost.getByRole('checkbox', { name: 'Select all rows' }).check();
  await page.getByRole('button', { name: 'Add to the action plan' }).click();
  await expect(page.getByText('2 actions added to the action plan of research.')).toBeVisible();
  await page.getByRole('button', { name: 'Track in research' }).click();
  await expect(page.getByText('2 queries research can now track.')).toBeVisible();

  await page.getByRole('tab', { name: /^Low click rate \(1\)$/ }).click();
  const low = page.getByRole('table', { name: 'Low click rate' });
  await low.getByRole('checkbox', { name: 'Select best flat white harbor' }).check();
  await page.getByRole('button', { name: 'Add to the content plan' }).click();
  await expect(page.getByText('0 headlines added to the content plan.')).toBeVisible();
  const skipped = page.getByRole('listitem').filter({ hasText: 'The content plan has this headline already.' });
  await expect(skipped).toContainText('best flat white harbor');

  await page.getByRole('tab', { name: /^Losing clicks \(1\)$/ }).click();
  const losing = page.getByRole('table', { name: 'Losing clicks' });
  await losing.getByRole('checkbox', { name: 'Select all rows' }).check();
  await expect(page.getByRole('button', { name: 'Track in research' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Add to the action plan' }).click();
  await expect(page.getByText('1 action added to the action plan of research.')).toBeVisible();
  await noSeriousFinding(page);
});

test('indexing shows the checks left today and the state of each page, and checks pages within the quota', async ({ page, openAs }) => {
  await openAs('site-data', `${search}/indexing`);
  const quota = page.getByRole('region', { name: 'Checks of today' });
  await expect(quota.getByText('Checks left today')).toBeVisible();
  await expect(page.getByText(/^The source allows 2,000 checks a day\. 400 of them are kept for people and agents/)).toBeVisible();
  const states = page.getByRole('table', { name: 'Index states of the pages' });
  await expect(states.locator('tbody tr')).toHaveCount(4);
  const brunch = states.getByRole('row', { name: /\/menu\/brunch/ });
  await expect(brunch).toContainText('Not in the index');
  await expect(brunch).toContainText('The page left the index since its check before.');
  await expect(states.getByRole('row', { name: /\/blog\/cold-brew/ })).toContainText('Search Console did not answer within 30 seconds.');
  await expect(states.getByRole('link', { name: 'Open the report' }).first()).toHaveAttribute('href', /^https:\/\/search\.google\.com\//);
  await page.getByRole('combobox', { name: 'State' }).selectOption('Not in the index');
  await expect(page).toHaveURL(/state=not_indexed/);
  await expect(states.locator('tbody tr')).toHaveCount(1);
  await page.getByRole('combobox', { name: 'State' }).selectOption('Every state');
  await expect(states.locator('tbody tr')).toHaveCount(4);
  await noSeriousFinding(page);

  const addresses = page.getByRole('textbox', { name: /^Addresses to check, one on each line/ });
  await addresses.fill('https://green-bikes.example.com/');
  await page.getByRole('button', { name: 'Check', exact: true }).click();
  await expect(page.getByText('The connected Search Console property sc-domain:harbor-cafe.example.com does not cover https://green-bikes.example.com/.')).toBeVisible();
  const site = 'https://harbor-cafe.example.com';
  await addresses.fill(`${site}/gift-cards\n${site}/events\n${site}/jobs`);
  await page.getByRole('button', { name: 'Check', exact: true }).click();
  const asked = page.getByRole('status').filter({ hasText: '3 pages asked.' });
  await expect(asked).toContainText("Today's inspections are used; 2 pages are checked tomorrow.");
  await expect(states.getByRole('row', { name: /\/gift-cards/ })).toContainText('In the index', { timeout: 15_000 });
  await expect(states.getByRole('row', { name: /\/events/ })).toContainText('Waits until Dec 21, 2026');
});

test('indexing without a source that checks the index says what works without one', async ({ page, openAs }) => {
  await openAs('site-data', '/projects/green-bikes/site-data/indexing');
  await expect(page.getByRole('heading', { name: 'No source checks the index for this project yet' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Connect a source' })).toHaveAttribute('href', '/projects/green-bikes/site-data/sources');
});

test('visits show the measures the sources give against the days before, the rows by channel, and answer engines apart', async ({ page, openAs }) => {
  await openAs('site-data', `${search}/visits`);
  const totals = page.getByRole('region', { name: 'Totals of the period' });
  await expect(totals.getByText('Sessions', { exact: true })).toBeVisible();
  await expect(totals.getByText(/on the days before$/).first()).toBeVisible();
  await expect(page.getByText('Not given by the connected sources: Revenue')).toBeVisible();
  await expect(page.getByRole('slider', { name: 'Sessions by day' })).toHaveAttribute('aria-valuetext', /^Dec 19, 2026\. This period /);
  await expect(page.getByText('28 days, 2 not read yet, hatched, 1 the source may not have counted in full, 3 the source may still change')).toBeVisible();
  await expect(page.getByText('Nov 22, 2026 to Dec 19, 2026, from Umami')).toBeVisible();
  const rows = page.getByRole('table', { name: 'Visit rows' });
  await expect(rows.locator('tbody tr')).toHaveCount(8);
  await expect(rows.locator('tbody tr').first()).toContainText('Organic search');
  await expect(page.getByRole('heading', { name: 'Sessions by answer engine' })).toBeVisible();
  await expect(page.getByText('OpenAI', { exact: true }).first()).toBeVisible();
  const landing = page.getByRole('table', { name: 'Landing pages of answer engine visits' });
  await expect(landing.locator('tbody tr')).toHaveCount(5);
  await expect(landing.locator('tbody tr').first()).toContainText('/menu/brunch');
  await noSeriousFinding(page);

  await page.getByLabel('Group by').selectOption('Source');
  await expect(page).toHaveURL(/group=source/);
  await expect(rows).toContainText('chatgpt.com');
  await expect(rows).toContainText('No source named');
  await page.getByRole('combobox', { name: 'Channel' }).selectOption('Answer engines');
  await expect(page).toHaveURL(/channel=answer_engine/);
  await expect(rows.locator('tbody tr')).toHaveCount(2);
  await page.getByLabel('Measure').selectOption('Users');
  await expect(page.getByRole('slider', { name: 'Users by day' })).toBeVisible();
});

test('visits without a visits source say what works without one', async ({ page, openAs }) => {
  await openAs('site-data', '/projects/green-bikes/site-data/visits');
  await expect(page.getByRole('heading', { name: 'No source gives visits for this project yet' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Connect a source' })).toHaveAttribute('href', '/projects/green-bikes/site-data/sources');
});

test('a source connects with a property of this project, shows its first import, and leaves its days when disconnected', async ({ page, openAs }) => {
  await openAs('site-data', `${search}/sources`);
  const bing = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Bing Webmaster Tools' }) });
  await bing.getByRole('button', { name: 'Choose the property' }).click();
  await expect(bing.getByRole('radio', { name: /green-bikes/ })).toBeDisabled();
  await bing.getByRole('radio', { name: /harbor-cafe/ }).check();
  await bing.getByRole('button', { name: 'Connect' }).click();
  await expect(bing.getByText('First import', { exact: true })).toBeVisible();
  await expect(bing.getByRole('progressbar', { name: 'Days imported' })).toBeVisible();
  await expect(bing.getByText('Ready', { exact: true })).toBeVisible({ timeout: 20_000 });
  await expect(bing.getByText(/^480 days of search figures stored/)).toBeVisible();
  await bing.getByRole('button', { name: 'Disconnect' }).click();
  await expect(bing.getByRole('button', { name: 'Choose the property' })).toBeVisible();

  const plausible = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Plausible' }) });
  await expect(plausible.getByRole('link', { name: 'Add an account' })).toHaveAttribute('href', '/settings/plugins/ever.site-source.plausible');

  const terms = page.getByRole('region', { name: 'Brand terms' });
  await expect(terms.getByText('Made from the name and the domain of the project until you save your own.')).toBeVisible();
  await terms.getByLabel(/One term on each line/).fill('harbor cafe\nharborcafe');
  await terms.getByRole('button', { name: 'Save the terms' }).click();
  await expect(terms.getByText('Saved for this project.')).toBeVisible();
  await noSeriousFinding(page);
});

test('a source with more than one account asks which one reads, and the connection names it', async ({ page, openAs }) => {
  await openAs('site-data', '/projects/green-bikes/site-data/sources');
  const google = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Google Search Console' }) });
  await google.getByRole('button', { name: 'Choose the property' }).click();
  const account = google.getByRole('combobox', { name: /^The account at Google Search Console/ });
  await expect(account).toHaveValue('');
  await expect(account.getByRole('option', { name: 'ines@example.com' })).toHaveCount(1);
  await expect(google.getByRole('radio', { name: /^https:\/\/green-bikes\.example\.com\/$/ })).toBeEnabled();
  await account.selectOption({ label: 'clients@example.com' });
  const blog = google.getByRole('radio', { name: 'https://green-bikes.example.com/blog/' });
  await blog.check();
  await google.getByRole('button', { name: 'Connect' }).click();
  await expect(google.getByText('Read with clients@example.com')).toBeVisible();
  await noSeriousFinding(page);
});

test('a property of a whole domain says that only the figures of the project are read', async ({ page, openAs }) => {
  await openAs('site-data', '/projects/green-bikes/site-data/sources');
  const google = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Google Search Console' }) });
  await google.getByRole('button', { name: 'Choose the property' }).click();
  await google.getByRole('combobox', { name: /^The account at Google Search Console/ }).selectOption({ label: 'clients@example.com' });
  const onlyOwn = 'Only the figures of green-bikes.example.com are read';
  await expect(google.getByText(onlyOwn)).toHaveCount(1);
  await google.getByRole('radio', { name: /^sc-domain:example\.com/ }).check();
  await google.getByRole('button', { name: 'Connect' }).click();
  await expect(google.getByRole('button', { name: 'Disconnect' })).toBeVisible();
  await expect(google.getByText(onlyOwn)).toBeVisible();
});

test('somebody who only reads is not offered the properties of an account', async ({ page, openAs }) => {
  await openAs('site-data-viewer', `${search}/sources`);
  const bing = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Bing Webmaster Tools' }) });
  await expect(bing).toBeVisible();
  await expect(page.getByRole('button', { name: 'Choose the property' })).toHaveCount(0);
});

test('a project without a source says what works without one and leads to the sources', async ({ page, openAs }) => {
  await openAs('site-data', '/projects/green-bikes/site-data');
  await expect(page.getByRole('heading', { name: 'No source gives search figures for this project yet' })).toBeVisible();
  await page.getByRole('link', { name: 'Connect a source' }).click();
  await expect(page).toHaveURL('/projects/green-bikes/site-data/sources');
  await page.goto('/projects/green-bikes/site-data/next');
  await expect(page.getByRole('heading', { name: 'No source gives search figures for this project yet' })).toBeVisible();
});
