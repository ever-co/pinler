// SPDX-License-Identifier: Apache-2.0
// Research by hand: a run is priced while its form is filled, then started, repeated or saved; the history is filtered
// over every run; and the page of a run shows what it found, with the findings behind each recommendation.
import { readFile } from 'node:fs/promises';
import type { Locator, Page } from '@playwright/test';
import { runIds } from '../stand-in/research.ts';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { countOf, loseFirstAnswer } from './lost-answer.ts';

const project = '/projects/harbor-cafe';
const runPage = (id: string) => `${project}/runs/${id}`;
const phone = { width: 375, height: 812 };
/** Where the pictures of the screens go when a person asks for them. */
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;

/** Every text reaches its contrast in the light theme and in the dark one; the pictures show both. */
async function inBothThemes(page: Page, name: string, engine: string) {
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await noSeriousFinding(page);
    if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png`, fullPage: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

const fits = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
/** A figure as its label with its value beside it. */
const expectFigure = (part: Locator, label: string, value: string) =>
  expect(part.locator('dt', { hasText: label }).locator('xpath=following-sibling::dd[1]')).toHaveText(value);
const price = (page: Page) => page.getByRole('complementary', { name: 'Price of one run' });

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

test.describe('a new run', () => {
  test('is priced while the form is filled, then started, and its page fills itself', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/research`);
    const start = page.getByRole('button', { name: 'Run research' });
    await expect(page.getByRole('radio', { name: /^Made-up audit/ })).toBeChecked();
    await expect(price(page).getByText('Fill in the required fields to see the price.')).toBeVisible();
    await expect(start).toBeDisabled();

    await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
    await page.getByLabel('Pages to read').fill('5');
    await expect(price(page).getByText('One run reserves 5 supplier calls.')).toBeVisible();
    await expect(price(page).getByText('At most $0.01')).toBeVisible();
    await expect(price(page)).toContainText('Previously reported cost: 0.002–0.02 USD, from 21 comparable runs.');
    await inBothThemes(page, 'new-priced', testInfo.project.name);

    await start.click();
    await expect(page).toHaveURL(new RegExp(`${project}/runs/00000000-0000-4000-8000-000000006001$`));
    await expect(page.getByText('Research in progress. Evidence will appear here when collection completes.')).toBeVisible();
    await expect(page.getByRole('region', { name: 'Observations' }).getByRole('listitem')).toHaveCount(5);
    await expect(page.getByText('Research in progress.')).toHaveCount(0);
  });

  test('waits for the price of what the form asks', async ({ page, openAs }) => {
    let answerPrice = () => undefined as void;
    const holdPrice = () => new Promise<void>((resolve) => (answerPrice = resolve));
    let held = holdPrice();
    await page.route('**/runs/price', async (route) => {
      await held;
      await route.continue();
    });
    await openAs('key', `${project}/research`);
    await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
    await expect(price(page).getByText('Reading the price…')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Run research' })).toBeDisabled();
    answerPrice();
    await expect(price(page).getByText('At most $0.002')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Run research' })).toBeEnabled();

    held = holdPrice();
    await page.getByLabel('Pages to read').fill('5');
    await expect(page.getByRole('button', { name: 'Run research' })).toBeDisabled();
    await page.getByRole('radio', { name: 'Schedule recurring research' }).check();
    await expect(page.getByRole('button', { name: 'Create schedule' })).toBeDisabled();
    await page.getByRole('radio', { name: 'Save to watchlist' }).check();
    await expect(page.getByRole('button', { name: 'Save watchlist item' })).toBeEnabled();
    await page.getByRole('radio', { name: 'Run once' }).check();
    answerPrice();
    await expect(price(page).getByText('At most $0.01')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Run research' })).toBeEnabled();
  });

  test('without a price says so before it can start', async ({ page, openAs }) => {
    await page.route('**/runs/price', (route) => route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message: 'The price list does not answer.' } }));
    await openAs('key', `${project}/research`);
    await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
    await expect(price(page).getByText('The price could not be read. The provider may still charge for each run.')).toBeVisible();
    await page.getByRole('button', { name: 'Run research' }).click();
    await expect(page).toHaveURL(new RegExp(`${project}/runs/`));
  });

  test('is paid once when its answer gets lost and a person clicks again', async ({ page, openAs }) => {
    await openAs('key', `${project}/research`);
    const before = await countOf(page, 'harbor-cafe', 'runs');
    await loseFirstAnswer(page, '**/projects/harbor-cafe/runs');
    await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
    await page.getByRole('button', { name: 'Run research' }).click();
    await expect(price(page).getByRole('alert')).toBeVisible();
    expect(await countOf(page, 'harbor-cafe', 'runs')).toBe(before + 1);
    await page.getByRole('button', { name: 'Run research' }).click();
    await expect(page).toHaveURL(new RegExp(`${project}/runs/00000000-0000-4000-8000-000000006001$`));
    expect(await countOf(page, 'harbor-cafe', 'runs')).toBe(before + 1);
  });

  test('is scheduled once when its answer gets lost and a person clicks again', async ({ page, openAs }) => {
    await openAs('key', `${project}/research`);
    const before = await countOf(page, 'harbor-cafe', 'schedules');
    await loseFirstAnswer(page, '**/projects/harbor-cafe/schedules');
    await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
    await page.getByRole('radio', { name: 'Schedule recurring research' }).check();
    await page.getByRole('button', { name: 'Create schedule' }).click();
    await expect(price(page).getByRole('alert')).toBeVisible();
    expect(await countOf(page, 'harbor-cafe', 'schedules')).toBe(before + 1);
    await page.getByRole('button', { name: 'Create schedule' }).click();
    await expect(page).toHaveURL(`${project}/schedules`);
    expect(await countOf(page, 'harbor-cafe', 'schedules')).toBe(before + 1);
  });

  test('has its price under the form when Ever SI takes the room beside it', async ({ page, openAs }) => {
    await page.setViewportSize({ width: 1200, height: 900 });
    await openAs('key', `${project}/research`);
    const field = page.getByLabel('Page address');
    const widthOf = async (found: Locator) => (await found.boundingBox())?.width ?? 0;
    const topOf = async (found: Locator) => (await found.boundingBox())?.y ?? 0;
    await expect(field).toBeVisible();
    expect(await topOf(price(page))).toBeLessThan(await topOf(field));

    await page.getByRole('navigation', { name: 'Project navigation' }).getByRole('button', { name: 'Ever SI', exact: true }).click();
    await expect(page.getByRole('complementary', { name: 'Ever SI', exact: true })).toBeVisible();
    expect(await topOf(price(page))).toBeGreaterThan(await topOf(field));
    expect(await widthOf(field)).toBeGreaterThan(320);
  });

  test('that the server refuses says why, and its price as well', async ({ page, openAs }) => {
    await openAs('key', `${project}/research`);
    await page.getByLabel('Page address').fill('the menu');
    await expect(price(page).getByRole('alert')).toHaveText('Invalid operation inputs.');
    await page.getByRole('button', { name: 'Run research' }).click();
    await expect(page).toHaveURL(`${project}/research`);
    await expect(price(page).getByRole('alert')).toHaveText(['Invalid operation inputs.', 'Invalid operation inputs.']);
  });

  test('can keep its estimate, repeat, or wait on the watchlist', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/research`);
    await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
    await page.getByRole('button', { name: 'Save this estimate' }).click();
    await expect(page.getByText('Estimate saved.')).toBeVisible();

    await page.getByRole('radio', { name: 'Schedule recurring research' }).check();
    await page.getByLabel('Check every').selectOption('Week');
    await page.getByRole('button', { name: 'Create schedule' }).click();
    await expect(page).toHaveURL(`${project}/schedules`);
    const schedules = page.getByRole('table', { name: 'Recurring checks' }).locator('tbody tr');
    await expect(schedules).toHaveCount(3);
    await expect(schedules.nth(0)).toContainText('https://harbor-cafe.example.com/menu');
    await expect(schedules.nth(0)).toContainText('Every week');

    await page.goto(`${project}/research`);
    await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
    await page.getByRole('radio', { name: 'Save to watchlist' }).check();
    await expect(page.getByLabel('Item type')).toHaveValue('page');
    await page.getByLabel('Watchlist name').fill('The menu');
    await inBothThemes(page, 'new-watch', testInfo.project.name);
    await page.getByRole('button', { name: 'Save watchlist item' }).click();
    await expect(page).toHaveURL(new RegExp(`${project}/watchlist#watch-`));
    await expect(page.getByRole('listitem').filter({ hasText: 'The menu' }).first()).toBeInViewport();
  });

  test('from saved evidence costs nothing and cannot repeat', async ({ page, openAs }) => {
    await openAs('key', `${project}/research`);
    await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
    await page.getByRole('radio', { name: 'Schedule recurring research' }).check();
    await page.getByLabel('Saved evidence (JSON)').fill('{"title":"Menu"}');
    await expect(page.getByRole('radio', { name: 'Schedule recurring research' })).toBeDisabled();
    await expect(page.getByText('Imported evidence is a single observation. Use live collection for recurring checks.')).toBeVisible();
    await expect(page.getByRole('radio', { name: 'Run once' })).toBeChecked();
    await expect(price(page).getByText('One run reserves 0 supplier calls.')).toBeVisible();
  });

  test('takes plain JSON for an operation its supplier describes no form for', async ({ page, openAs }) => {
    await openAs('key', `${project}/research`);
    await page.getByLabel('Operation').selectOption('Domain research');
    const input = page.getByLabel('Provider input (JSON)');
    await input.fill('{"domain":');
    await expect(page.getByText('Enter a JSON object for this provider.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Run research' })).toBeDisabled();
    await input.fill('{"domain":"example.com"}');
    await expect(price(page).getByText('1 metered run per check.')).toBeVisible();
    await expect(price(page).getByText('No comparable cost data is available.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Run research' })).toBeEnabled();
  });

  test('needs a supplier that is set up', async ({ page, openAs }) => {
    await openAs('key', `${project}/research`);
    await expect(page.getByRole('radio', { name: /^Made-up keywords.*setup required$/ })).toBeDisabled();
    await expect(page.getByRole('link', { name: 'Set up Made-up keywords' })).toHaveAttribute('href', `${project}/providers#provider-made-up-keywords`);
    const answer = await page.request.patch('/api/v1/providers/made-up-audit/settings', { data: { enabled: false } });
    expect(answer.ok()).toBe(true);
    await page.reload();
    await expect(page.getByRole('heading', { name: 'No research providers available' })).toBeVisible();
    await expect(page.getByRole('main').getByRole('link', { name: 'Open Providers' })).toHaveAttribute('href', `${project}/providers`);
  });
});

test.describe('the run history', () => {
  test('lists the newest runs first and reads more', async ({ page, openAs }, testInfo) => {
    await openAs('key', `${project}/runs`);
    const rows = page.getByRole('table', { name: 'Recorded runs' }).locator('tbody tr');
    await expect(rows).toHaveCount(20);
    await expect(rows.nth(0)).toContainText('harbor cafe');
    await expect(rows.nth(0)).toContainText('0.045 USD');
    await expect(rows.nth(1)).toContainText('Made-up audit · Page audit');
    await expect(rows.nth(2).getByRole('img', { name: 'From a schedule' })).toBeVisible();
    await expect(rows.nth(4)).toContainText('Failed');
    await expect(page.getByText('20 runs shown')).toBeVisible();
    await inBothThemes(page, 'runs', testInfo.project.name);

    await page.getByRole('button', { name: 'Load more' }).click();
    await expect(rows).toHaveCount(26);
    await expect(page.getByRole('button', { name: 'Load more' })).toHaveCount(0);
  });

  test('is filtered over every run, by status and by provider', async ({ page, openAs }) => {
    await openAs('key', `${project}/runs`);
    const history = page.getByRole('region', { name: 'Recorded runs' });
    const rows = history.getByRole('table').locator('tbody tr');
    await history.getByLabel('Status').selectOption('Failed');
    await expect(rows).toHaveCount(1);
    await expect(page.getByText('1 run shown')).toBeVisible();
    await history.getByLabel('Provider').selectOption('Made-up keywords');
    await expect(page.getByText('No recorded run has this status and provider.')).toBeVisible();
    await history.getByLabel('Status').selectOption('All states');
    await expect(rows).toHaveCount(2);
    await rows.nth(0).getByRole('link', { name: 'harbor cafe' }).click();
    await expect(page).toHaveURL(runPage(runIds.keywords));
  });

  test('of a project without runs leads to the first one, also on a phone', async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(phone);
    await openAs('key', '/projects/green-bikes/runs');
    await expect(page.getByRole('heading', { name: 'No runs recorded' })).toBeVisible();
    await expect(page.getByRole('link', { name: 'Start research' })).toHaveAttribute('href', '/projects/green-bikes/research');
    await inBothThemes(page, 'runs-empty-phone', testInfo.project.name);
  });
});

test.describe('the page of a run', () => {
  test('shows its facts, and a mark of a recommendation leads to its finding', async ({ page, openAs }, testInfo) => {
    await openAs('key', runPage(runIds.audit));
    await expect(page.getByRole('heading', { level: 2, name: 'https://harbor-cafe.example.com/menu' })).toBeVisible();
    const facts = page.getByRole('list', { name: 'Facts of this run' });
    await expect(facts).toContainText('Made-up audit · Page audit');
    await expect(facts).toContainText('Took 42 seconds');
    const advice = page.getByRole('region', { name: 'Recommendations' });
    await expect(advice.getByRole('listitem')).toHaveCount(3);
    await expect(advice.getByText('High priority')).toBeVisible();
    await expect(advice.getByRole('link')).toHaveText(['2', '1', '5', '4']);
    await inBothThemes(page, 'run', testInfo.project.name);

    const found = page.getByRole('region', { name: 'Observations' });
    await found.getByLabel('Filter by type').selectOption('Page text');
    await expect(found.getByRole('listitem')).toHaveCount(1);
    await advice.getByRole('link', { name: 'Evidence 4' }).click();
    await expect(found.getByRole('listitem')).toHaveCount(5);
    await expect(page.locator('#finding-4')).toBeInViewport();
    await expect(page).toHaveURL(`${runPage(runIds.audit)}#finding-4`);
    await page.locator('#finding-4').getByText('Observation details').click();
    await expect(page.locator('#finding-4')).toContainText(['/img/room.jpg', '/img/cake.jpg'].join(', '));
  });

  test('of figures opens as a table to sort, and as a list on a mark', async ({ page, openAs }, testInfo) => {
    await openAs('key', runPage(runIds.keywords));
    const found = page.getByRole('region', { name: 'Observations' });
    const rows = found.getByRole('table', { name: 'Observations' }).locator('tbody tr');
    await expect(rows).toHaveCount(8);
    await expect(rows.nth(7)).toContainText('Unavailable');
    await found.getByRole('button', { name: 'Difficulty' }).click();
    await expect(rows.nth(0)).toContainText('best flat white');
    await inBothThemes(page, 'run-keywords', testInfo.project.name);

    await page.getByRole('link', { name: 'Evidence 5' }).click();
    await expect(page.locator('#finding-5')).toBeInViewport();
    await expect(page.locator('#finding-5')).toContainText('Search volume · 390');
    await found.getByRole('button', { name: 'Show as a table' }).click();
    await expect(rows).toHaveCount(8);
    await found.getByRole('button', { name: 'Show as a list' }).click();
    await expect(found.getByRole('listitem')).toHaveCount(8);
    await page.goto(`${runPage(runIds.keywords)}#finding-8`);
    await expect(page.locator('#finding-8')).toBeInViewport();
  });

  test('of an answer says how each source is tied to it', async ({ page, openAs }, testInfo) => {
    await openAs('key', runPage(runIds.answers));
    await expect(page.getByText('No recommendations recorded.')).toBeVisible();
    await expect(page.getByRole('list', { name: 'Facts of this run' })).toContainText('From a schedule');
    const own = page.locator('#finding-2');
    await expect(own).toContainText('Project source · harbor-cafe.example.com');
    await expect(own).toContainText('The answer identifies this page as source 1.');
    await expect(own).toContainText('Showing 1 of 3 matching passages.');
    await expect(own).toContainText('Source excerpt · Open from seven, every day.');
    await expect(page.locator('#finding-3')).toContainText('Competing source');
    await expect(page.locator('#finding-3')).toContainText('The source list includes this URL. No passage was identified.');
    await expect(page.locator('#finding-4')).toContainText('This saved citation has no recorded passage evidence.');
    await inBothThemes(page, 'run-answers', testInfo.project.name);
  });

  test('of an answer index says what its figures count', async ({ page, openAs }) => {
    await openAs('key', runPage(runIds.index));
    await expect(page.getByText('These figures describe the supplier’s answer index. An omitted domain or month has no reported count.')).toBeVisible();
    await expectFigure(page.locator('#finding-1'), 'Indexed mentions', '1,240');
    await expectFigure(page.locator('#finding-1'), 'Index platform', 'Google AI Overviews');
    await expectFigure(page.locator('#finding-2'), 'AI search volume', 'Unavailable');
    await expect(page.locator('#finding-3')).toContainText('Index receipt');
    await expectFigure(page.locator('#finding-3'), 'Rows returned', '2');
  });

  test('that failed says why, one that found nothing says so, and both can run again', async ({ page, openAs }, testInfo) => {
    await openAs('key', runPage(runIds.failed));
    await expect(page.getByRole('alert')).toHaveText('Collection was interrupted. Check supplier usage before starting another run.');
    await expect(page.getByRole('region', { name: 'Observations' })).toHaveCount(0);
    await inBothThemes(page, 'run-failed', testInfo.project.name);
    await page.getByRole('link', { name: 'Run again' }).click();
    await expect(page).toHaveURL(`${project}/research?run=${runIds.failed}`);
    await expect(page.getByLabel('Page address')).toHaveValue('https://harbor-cafe.example.com/old-menu');
    await expect(price(page).getByText('One run reserves 1 supplier call.')).toBeVisible();

    await page.goto(runPage(runIds.nothing));
    await expect(page.getByRole('heading', { name: 'No observations recorded.' })).toBeVisible();
    await page.goto(`${project}/runs/no-such-run`);
    await expect(page.getByRole('alert')).toHaveText('Run was not found.');
  });

  test('saves its evidence as a file', async ({ page, openAs }) => {
    await openAs('key', runPage(runIds.audit));
    const saving = page.waitForEvent('download');
    await page.getByRole('button', { name: 'Download evidence CSV' }).click();
    const file = await saving;
    expect(file.suggestedFilename()).toBe(`research-observations-${runIds.audit}.csv`);
    const rows = (await readFile(await file.path(), 'utf8')).trimEnd().split('\r\n');
    expect(rows).toHaveLength(6);
    expect(rows[1]).toContain(`"${runIds.audit}","made-up-audit","audit","2026-12-18T10:05:00.000Z","1","page-check","Title","Menu"`);
  });
});

test('the screens fit a phone, with the recommendations before the findings', async ({ page, openAs }, testInfo) => {
  await page.setViewportSize(phone);
  await openAs('key', `${project}/research`);
  await page.getByLabel('Page address').fill('https://harbor-cafe.example.com/menu');
  await expect(price(page).getByText('One run reserves 1 supplier call.')).toBeVisible();
  expect(await fits(page)).toBe(true);
  await inBothThemes(page, 'new-phone', testInfo.project.name);
  await page.goto(`${project}/runs`);
  await expect(page.getByText('20 runs shown')).toBeVisible();
  expect(await fits(page)).toBe(true);
  await inBothThemes(page, 'runs-phone', testInfo.project.name);
  await page.goto(runPage(runIds.audit));
  await expect(page.getByRole('main').getByRole('heading', { level: 2 })).toHaveText([
    'https://harbor-cafe.example.com/menu',
    'Recommendations',
    'Observations',
  ]);
  expect(await fits(page)).toBe(true);
  await inBothThemes(page, 'run-phone', testInfo.project.name);
});
