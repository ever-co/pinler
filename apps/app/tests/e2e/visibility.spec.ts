// SPDX-License-Identifier: Apache-2.0
import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';
import { expectOpenPage } from './menu.ts';

const prompts = '/projects/harbor-cafe/visibility/prompts';

/** A picture of the page beside the video of the test. In WebKit the test tool adds a style for each picture, which the
 * content policy of the server refuses; that refusal is the tool's, not the page's. */
async function capture(page: Page, problems: string[], path: string) {
  const before = problems.length;
  await page.screenshot({ path, fullPage: true });
  problems.splice(before);
}

const rowOf = (page: Page) => page.getByRole('navigation', { name: 'AI answers, pages' });
const openTab = (page: Page) => rowOf(page).locator('[aria-current="page"]');

/** Opens one of the pages people need less often, from the menu at the end of the row. */
async function openRare(page: Page, name: 'Engines' | 'Cost' | 'Settings') {
  await rowOf(page).getByRole('button', { name: 'More' }).click();
  await page.getByRole('menuitem', { name, exact: true }).click();
  await expect(openTab(page)).toHaveText([name]);
}

const filtersOf = (page: Page) => page.getByRole('search', { name: 'Filter the prompts' });

/** 113 good lines with 7 bad ones among them: two empty, two too long, three repeats. */
function pastedLines() {
  const lines = Array.from({ length: 113 }, (_, place) => `Which cafe near the harbor serves breakfast number ${place + 1}`);
  lines.splice(2, 0, '');
  lines.splice(7, 0, 'x'.repeat(301));
  lines.splice(12, 0, 'Best breakfast spot near the harbor in Portland');
  lines.splice(13, 0, 'best breakfast spot near the harbor in Portland 2026?');
  lines.splice(20, 0, 'Which cafe near the harbor serves breakfast number 1!');
  lines.splice(30, 0, '   ');
  lines.splice(40, 0, 'y'.repeat(400));
  return lines;
}

test('120 pasted lines with 7 bad ones save 113 and name the 7 with their line', async ({ page, openAs }) => {
  await openAs('visibility', prompts);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Prompts');
  await expect(page.getByText('11 of 12 prompts asked')).toBeVisible();
  await page.getByRole('button', { name: 'Paste many' }).click();
  const dialog = page.getByRole('dialog', { name: 'Paste many prompts' });
  const lines = pastedLines();
  expect(lines).toHaveLength(120);
  await dialog.getByLabel('Prompts, one a line').fill(lines.join('\n'));
  await dialog.getByLabel('Tags').fill('breakfast, pasted');
  await noSeriousFinding(page);
  await dialog.getByRole('button', { name: 'Save the prompts' }).click();
  const report = dialog.getByRole('region', { name: 'What the paste saved' });
  await expect(report.getByRole('status')).toHaveText(/113 saved\s*7 lines left out/);
  const skipped = report.getByRole('list', { name: 'Lines left out' }).getByRole('listitem');
  await expect(skipped).toHaveCount(7);
  const named = await skipped.locator('span:first-child').allInnerTexts();
  expect(named).toEqual(['Line 3', 'Line 8', 'Line 13', 'Line 14', 'Line 21', 'Line 31', 'Line 41']);
  await expect(skipped.nth(0)).toContainText('The line is empty.');
  await expect(skipped.nth(1)).toContainText('Keep each question between 1 and 300 characters.');
  await expect(skipped.nth(2)).toContainText('The same prompt is saved already or stands on a line above.');
  await dialog.getByRole('button', { name: 'Done' }).click();
  await expect(page.getByText('124 of 125 prompts asked')).toBeVisible();
  await filtersOf(page).getByLabel(/^Tag/).selectOption('pasted');
  await page.getByRole('searchbox', { name: 'Search' }).fill('number 113');
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await expect(table.locator('tbody tr')).toHaveCount(1);
  await expect(table.locator('tbody tr')).toContainText('breakfast, pasted');
  await expect(page).toHaveURL(/tag=pasted/);
});

test('a prompt is added with a market, a persona and tags, then changed and turned off', async ({ page, openAs }) => {
  await openAs('visibility', prompts);
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await page.getByRole('button', { name: 'Add a prompt' }).click();
  const adding = page.getByRole('dialog', { name: 'Add a prompt' });
  await adding.getByLabel('Question').fill('Where to get a birthday cake by the harbor?');
  await adding.getByLabel('Market').selectOption('GB · en');
  await adding.getByLabel('Persona').selectOption('Cafe owner');
  await adding.getByLabel('Tags').fill('cakes, local, cakes');
  await adding.getByRole('button', { name: 'Save' }).click();
  await expect(adding).toHaveCount(0);
  const added = table.getByRole('row', { name: /birthday cake/ });
  await expect(added).toContainText('cakes, local');
  await expect(added).toContainText('Cafe owner');
  await expect(added).toContainText('GB · en');
  await expect(added).toContainText('Asked');

  await page.getByRole('button', { name: 'Add a prompt' }).click();
  await adding.getByLabel('Question').fill('where to get a BIRTHDAY cake by the harbor');
  await adding.getByLabel('Market').selectOption('GB · en');
  await adding.getByRole('button', { name: 'Save' }).click();
  await expect(adding.getByRole('alert')).toContainText('This project already has this prompt.');
  await adding.getByRole('button', { name: 'Cancel' }).click();

  await table.getByRole('button', { name: 'Change the prompt: Best clam chowder in Maine' }).click();
  const changing = page.getByRole('dialog', { name: 'Change a prompt' });
  await expect(changing.getByLabel('Market')).toHaveText('US · en');
  await changing.getByLabel('Question').fill('Best clam chowder in Portland');
  await changing.getByLabel('Persona').selectOption('Office manager');
  await changing.getByLabel('Tags').fill('lunch, local');
  await changing.getByRole('button', { name: 'Save' }).click();
  const changed = table.getByRole('row', { name: /Best clam chowder in Portland/ });
  await expect(changed).toContainText('local');
  await expect(changed).toContainText('lunch');
  await expect(changed).toContainText('Office manager');

  await expect(page.getByText('12 of 13 prompts asked')).toBeVisible();
  await changed.getByRole('checkbox', { name: 'Select Best clam chowder in Portland' }).check();
  await page.getByRole('button', { name: 'Turn off' }).click();
  await expect(changed).toContainText('Off');
  await expect(page.getByText('11 of 13 prompts asked')).toBeVisible();
  await filtersOf(page).getByLabel('State').selectOption('Off');
  await expect(table.locator('tbody tr')).toHaveCount(2);
  await table.getByRole('button', { name: 'Change the prompt: Where to buy gift cards for a local cafe' }).click();
  await changing.getByLabel('Ask this prompt').check();
  await changing.getByRole('button', { name: 'Save' }).click();
  await expect(table.locator('tbody tr')).toHaveCount(1);
  await table.getByRole('checkbox', { name: 'Select all rows' }).check();
  await page.getByRole('button', { name: 'Turn on' }).click();
  await expect(page.getByText('13 of 13 prompts asked')).toBeVisible();
});

test('after a downgrade the oldest prompts that are on stay asked and the rest wait', async ({ page, openAs }) => {
  await openAs('visibility-downgraded', prompts);
  await expect(page.getByText('10 of 12 prompts asked')).toBeVisible();
  await expect(page.getByText('The plan asks at most 10 prompts per project.')).toBeVisible();
  await expect(page.getByText('1 prompt that is on waits: the plan asks the 10 oldest that are on.')).toBeVisible();
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await filtersOf(page).getByLabel('State').selectOption('Waiting');
  await expect(table.locator('tbody tr')).toHaveCount(1);
  await expect(table.locator('tbody tr')).toContainText('Cafes that take reservations for brunch');
  await filtersOf(page).getByLabel('State').selectOption('Every state');
  const oldest = table.getByRole('row', { name: /Best breakfast spot near the harbor/ });
  await oldest.getByRole('checkbox', { name: /^Select / }).check();
  await page.getByRole('button', { name: 'Turn off' }).click();
  await expect(oldest).toContainText('Off');
  await expect(table.getByRole('row', { name: /reservations for brunch/ })).toContainText('Asked');
  await expect(page.getByText(/waits: the plan asks/)).toHaveCount(0);

  await page.getByRole('button', { name: 'Add a prompt' }).click();
  const adding = page.getByRole('dialog', { name: 'Add a prompt' });
  await adding.getByLabel('Question').fill('Which cafe has the best view of the lighthouse?');
  await adding.getByRole('button', { name: 'Save' }).click();
  await expect(adding.getByRole('alert')).toContainText('The plan asks at most 10 prompts per project.');
});

test('a project without a brand or prompts says how to start', async ({ page, openAs }) => {
  await openAs('visibility', '/projects/green-bikes/visibility');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Visibility in answers');
  await expect(page.getByRole('heading', { name: 'No brand yet' })).toBeVisible();
  await page.getByRole('link', { name: 'Go to the prompts' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Prompts');
  await expect(page.getByText('This project has no prompts yet. Add one, or paste many at once.')).toBeVisible();
  await expectOpenPage(page, 'visibility');
  await noSeriousFinding(page);
});

test('the answers page of a project that asked nothing yet leads to the engines, and a filter without a match says so', async ({ page, openAs }) => {
  await openAs('visibility', '/projects/green-bikes/visibility/answers');
  const list = page.getByRole('region', { name: 'Answers', exact: true });
  await expect(list.getByRole('heading', { name: 'No answers in this period' })).toBeVisible();
  await noSeriousFinding(page);
  const told = page.getByRole('search', { name: 'Search the answers' }).getByLabel('Your brand');
  await told.selectOption('Named');
  await expect(list.getByRole('heading', { name: 'No answers match' })).toBeVisible();
  await told.selectOption('Named or not');
  await list.getByRole('link', { name: 'Choose the engines' }).click();
  await expect(page).toHaveURL(/\/projects\/green-bikes\/visibility\/engines/);
});

test('a model drafts the set-up, a refusal reads in its own words, and only what is ticked is saved', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/green-bikes/visibility/brand');
  const research = page.getByRole('region', { name: 'Draft it with a model' });
  await expect(research.getByLabel('Writing model').getByRole('option')).toHaveCount(2);
  await expect(research.getByText('Each draft is one paid call and counts toward the daily limit.')).toBeVisible();
  await research.getByLabel('Exact model').fill('declines');
  await research.getByRole('button', { name: 'Draft the set-up' }).click();
  await expect(research.getByText("I can't research this company.")).toBeVisible({ timeout: 15_000 });
  await research.getByLabel('Writing model').selectOption('Spare writer');
  await research.getByLabel('Exact model').fill('');
  await research.getByRole('button', { name: 'Draft it again' }).click();
  await expect(research.getByRole('form', { name: 'The draft' })).toBeVisible({ timeout: 15_000 });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('research.png'));
  await research.getByLabel('Two Wheel Yard').uncheck();
  await research.getByLabel('Green Bikes', { exact: true }).uncheck();
  await expect(research.getByText('The brand comes first')).toBeVisible();
  await research.getByLabel('Green Bikes', { exact: true }).check();
  await research.getByRole('button', { name: 'Save 5 items' }).click();
  await expect(page.getByRole('region', { name: 'Competitors', exact: true }).getByRole('row').nth(1)).toContainText('Bay Cycles');
  await expect(page.getByRole('region', { name: 'Personas', exact: true }).getByRole('row').nth(1)).toContainText('Weekend visitor');
  await expect(research.getByLabel('Two Wheel Yard')).not.toBeChecked();
  await expect(research.getByRole('checkbox')).toHaveCount(1);
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('research-dark.png'));
  await rowOf(page).getByRole('link', { name: 'Prompts' }).click();
  await expect(page.getByRole('button', { name: 'Change the prompt: who mends a bicycle on the same day' })).toBeVisible();
});

test('an item of the draft the server refuses is named, and the rest is saved', async ({ page, openAs }) => {
  await openAs('visibility', '/projects/green-bikes/visibility/brand');
  const refusal = { status: 422, code: 'invalid_domains', message: 'Enter a domain such as example.com.' };
  await page.route('**/visibility/companies', async (route) => {
    const isRefused = route.request().method() === 'POST' && route.request().postData()?.includes('Bay Cycles');
    if (isRefused) await route.fulfill({ status: 422, json: refusal });
    else await route.continue();
  });
  const research = page.getByRole('region', { name: 'Draft it with a model' });
  await research.getByRole('button', { name: 'Draft the set-up' }).click();
  await expect(research.getByRole('form', { name: 'The draft' })).toBeVisible({ timeout: 15_000 });
  await research.getByRole('button', { name: 'Save 6 items' }).click();
  await expect(research.getByRole('alert')).toHaveText('Not saved: “Bay Cycles”. Enter a domain such as example.com.');
  await expect(research.getByRole('checkbox')).toHaveCount(1);
  await expect(research.getByLabel('Bay Cycles')).toBeChecked();
  await expect(page.getByRole('region', { name: 'Personas', exact: true }).getByRole('row').nth(1)).toContainText('Weekend visitor');
  await noSeriousFinding(page);
});

test('a draft somebody started meanwhile is waited for, not paid twice', async ({ page, openAs }) => {
  await openAs('visibility', '/projects/green-bikes/visibility/brand');
  const research = page.getByRole('region', { name: 'Draft it with a model' });
  const start = research.getByRole('button', { name: 'Draft the set-up' });
  await expect(start).toBeEnabled();
  const elsewhere = await page.request.post('/api/v1/projects/green-bikes/visibility/setup', { data: { model: 'ever.model.spare' } });
  expect(elsewhere.ok()).toBe(true);
  await start.click();
  await expect(research.getByText('A draft of this project is being written already. Wait until it is there.')).toBeVisible();
  await expect(research.getByRole('form', { name: 'The draft' })).toBeVisible({ timeout: 15_000 });
});

test('a persona is added and changed, and a country becomes the default', async ({ page, openAs, problems }) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/brand');
  const personas = page.getByRole('region', { name: 'Personas', exact: true });
  await personas.getByRole('button', { name: 'Add a persona' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add a persona' });
  await dialog.getByLabel('Persona name').fill('Cafe owner');
  await dialog.getByRole('button', { name: 'Add a persona' }).click();
  await expect(dialog.getByText('The project has a persona with this name already.')).toBeVisible();
  await expect(dialog.getByLabel('Persona name')).toHaveValue('Cafe owner');
  await dialog.getByLabel('Persona name').fill('Night baker');
  await dialog.getByLabel('Place').fill('Bangor, Maine');
  await noSeriousFinding(page);
  await dialog.getByRole('button', { name: 'Add a persona' }).click();
  await expect(personas.getByRole('row').nth(3)).toContainText('Bangor, Maine');
  const markets = page.getByRole('region', { name: 'Countries and languages' });
  await markets.getByRole('button', { name: 'Make default: Germany, in German' }).click();
  await expect(markets.getByRole('listitem').first()).toContainText('Germany');
  await markets.getByLabel('Country').selectOption('Portugal');
  await markets.getByLabel('Language').selectOption('Portuguese');
  await markets.getByRole('button', { name: 'Add a country' }).click();
  await expect(markets.getByRole('listitem')).toHaveCount(4);
  await markets.getByRole('button', { name: 'Remove Portugal, in Portuguese' }).click();
  await expect(markets.getByRole('listitem')).toHaveCount(3);
  await noSeriousFinding(page);
  expect(problems).toEqual([]);
});

test('a project starts with its brand, and a competitor is added, changed, merged and no longer tracked', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/green-bikes/visibility');
  await page.getByRole('link', { name: 'Set the brand' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Brand and competitors');
  await expect(page.getByRole('region', { name: 'Competitors', exact: true })).toHaveCount(0);
  const brand = page.getByRole('region', { name: 'Your brand', exact: true });
  await brand.getByLabel('Name', { exact: true }).fill('Green Bikes');
  await brand.getByLabel('Other names').fill('GreenBikes\nGreen Bikes Portland, Inc.');
  await brand.getByLabel('Website').fill('no site');
  await brand.getByRole('button', { name: 'Start with this brand' }).click();
  await expect(brand.getByText('Enter a domain such as example.com, or an address with a path.')).toBeVisible();
  // What was typed is still there, to be corrected.
  await expect(brand.getByLabel('Website')).toHaveValue('no site');
  await expect(brand.getByLabel('Name', { exact: true })).toHaveValue('Green Bikes');
  await brand.getByLabel('Website').fill('green-bikes.example.com');
  await brand.getByRole('button', { name: 'Start with this brand' }).click();
  await expect(brand.getByRole('button', { name: 'Save the brand' })).toBeVisible();
  await expect(brand.getByLabel('Other names')).toHaveValue('GreenBikes\nGreen Bikes Portland, Inc.');

  const rivals = page.getByRole('region', { name: 'Competitors', exact: true });
  const tracked = rivals.getByRole('region', { name: 'Competitors, as a table' });
  await expect(rivals.getByText('No competitor yet.')).toBeVisible();
  const add = async (name: string, site: string) => {
    await rivals.getByRole('button', { name: 'Add a competitor' }).click();
    const dialog = page.getByRole('dialog', { name: 'Add a competitor' });
    await dialog.getByLabel('Name', { exact: true }).fill(name);
    await dialog.getByLabel('Sites').fill(site);
    await dialog.getByRole('button', { name: 'Add a competitor' }).click();
    await expect(dialog).toHaveCount(0);
  };
  await add('Bay Cycles', 'bay-cycles.example.com');
  await add('Bay Cycle Works', 'bay-works.example.com');
  await expect(tracked.getByRole('row')).toHaveCount(3);
  await rivals.getByRole('button', { name: 'Merge Bay Cycle Works into another company' }).click();
  const merge = page.getByRole('dialog', { name: 'Merge Bay Cycle Works into another company' });
  await expect(merge.getByText('A merge cannot be undone.')).toBeVisible();
  await expect(merge.getByLabel('Company that stays').getByRole('option')).toHaveText(['Pick a company', 'Bay Cycles', 'Green Bikes, your brand']);
  await expect(merge.getByRole('button', { name: 'Merge them' })).toBeDisabled();
  await merge.getByLabel('Company that stays').selectOption('Bay Cycles');
  await expect(merge.getByText('Merge Bay Cycle Works into Bay Cycles?')).toBeVisible();
  await noSeriousFinding(page);
  await merge.getByRole('button', { name: 'Merge them' }).click();
  await expect(tracked.getByRole('row')).toHaveCount(2);
  await expect(tracked.getByRole('row').nth(1)).toContainText('Bay Cycle Works');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('brand.png'));
  await rivals.getByRole('button', { name: 'Stop tracking Bay Cycles' }).click();
  await page.getByRole('dialog', { name: 'Stop tracking Bay Cycles' }).getByRole('button', { name: 'Stop tracking it' }).click();
  await expect(rivals.getByText('No competitor yet.')).toBeVisible();
  const found = rivals.getByRole('region', { name: 'Companies named in answers and not tracked, as a table' });
  await expect(found.getByRole('row')).toHaveCount(3);
  await found.getByRole('button', { name: 'Track Dockside Bakery' }).click();
  const track = page.getByRole('dialog', { name: 'Track Dockside Bakery' });
  await expect(track.getByLabel('Name', { exact: true })).toHaveValue('Dockside Bakery');
  await expect(track.getByLabel('Sites')).toHaveValue('dockside-bakery.example.com');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('track.png'));
  await track.getByRole('button', { name: 'Track it' }).click();
  await expect(tracked.getByText('dockside-bakery.example.com')).toBeVisible();
  await expect(found.getByRole('row')).toHaveCount(2);
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('brand-dark.png'));
});

test('the model that reads the answers is chosen with the brand, and a draft by another one does not change it', async ({ page, openAs }) => {
  await openAs('visibility', '/projects/green-bikes/visibility/brand');
  const brand = page.getByRole('region', { name: 'Your brand', exact: true });
  const model = brand.getByLabel('Model', { exact: true });
  await expect(model.getByRole('option')).toHaveText(['No model yet', 'Made-up writer', 'Spare writer']);
  await brand.getByLabel('Name', { exact: true }).fill('Green Bikes');
  await model.selectOption('Spare writer');
  await brand.getByLabel('Exact model').fill('spare-small');
  await noSeriousFinding(page);
  await brand.getByRole('button', { name: 'Start with this brand' }).click();
  await expect(brand.getByRole('button', { name: 'Save the brand' })).toBeVisible();
  await expect(model.getByRole('option')).toHaveText(['Made-up writer', 'Spare writer']);
  await expect(brand.getByLabel('Exact model')).toHaveValue('spare-small');

  const research = page.getByRole('region', { name: 'Draft it with a model' });
  await research.getByLabel('Writing model').selectOption('Made-up writer');
  await research.getByRole('button', { name: 'Draft the set-up' }).click();
  await expect(research.getByRole('form', { name: 'The draft' })).toBeVisible({ timeout: 15_000 });
  await expect(model).toHaveValue('ever.model.spare');
  await page.goto('/projects/green-bikes/visibility/settings');
  await expect(page.getByText('Verdicts come from spare-small, as set on the brand page.')).toBeVisible();
});

test('a brand somebody changed meanwhile is shown again and not saved over', async ({ page, openAs }) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/brand');
  const brand = page.getByRole('region', { name: 'Your brand', exact: true });
  await expect(brand.getByLabel('Other names')).toHaveValue('');
  const address = '/api/v1/projects/harbor-cafe/visibility/brand';
  const website = 'harbor-cafe.example.com';
  const elsewhere = await page.request.put(address, { data: { name: 'Harbor Cafe', website, otherNames: ['Harbor Coffee'], revision: 1 } });
  expect(elsewhere.ok()).toBe(true);

  await brand.getByLabel('How answers are read').selectOption('By the names alone');
  const save = brand.getByRole('button', { name: 'Save the brand' });
  await save.click();
  await expect(brand.getByText('Someone changed the brand since you opened it. Look at the names and sites shown now, then save again.')).toBeVisible();
  await expect(brand.getByLabel('Other names')).toHaveValue('Harbor Coffee');
  await noSeriousFinding(page);
  await save.click();
  await expect(brand.getByText('Saved', { exact: true })).toBeVisible();
  const kept = await (await page.request.get(address)).json();
  expect(kept).toMatchObject({ judgeMode: 'names', revision: 3, company: { otherNames: ['Harbor Coffee'] } });
});

test('prompts that name the brand are worked out, filtered, counted and set by hand apart from tags', async ({ page, openAs }) => {
  await openAs('visibility', prompts);
  await expect(page.getByText(/2 branded, 10 unbranded/)).toBeVisible();
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await filtersOf(page).getByLabel('Brand').selectOption('Branded');
  await expect(table.locator('tbody tr')).toHaveCount(2);
  await expect(page).toHaveURL(/brand=yes/);
  await filtersOf(page).getByLabel('Brand').selectOption('Every prompt');

  await table.getByRole('button', { name: 'Change the prompt: Best clam chowder in Maine' }).click();
  const changing = page.getByRole('dialog', { name: 'Change a prompt' });
  await expect(changing.getByLabel('Names the brand')).toHaveValue('auto');
  await changing.getByLabel('Names the brand').selectOption('Yes, set by hand');
  await changing.getByRole('button', { name: 'Save' }).click();
  const chowder = table.getByRole('row', { name: /Best clam chowder in Maine/ });
  await expect(chowder).toContainText('Branded · set by hand');
  await expect(chowder).toContainText('lunch');
  await expect(page.getByText(/3 branded, 9 unbranded/)).toBeVisible();

  const quiet = table.getByRole('row', { name: /quiet work/ });
  await table.getByRole('button', { name: 'Change the prompt: Is Harbor Cafe good for a quiet work morning?' }).click();
  await changing.getByLabel('Names the brand').selectOption('No, set by hand');
  await changing.getByRole('button', { name: 'Save' }).click();
  await expect(quiet).toContainText('Unbranded · set by hand');
  await table.getByRole('button', { name: 'Change the prompt: Is Harbor Cafe good for a quiet work morning?' }).click();
  await changing.getByLabel('Question').fill('Is Harbor Cafe good for a quiet work afternoon?');
  await changing.getByLabel('Names the brand').selectOption("Worked out from the brand's names");
  await changing.getByRole('button', { name: 'Save' }).click();
  await expect(quiet).toContainText('Branded');
  await expect(quiet).not.toContainText('set by hand');
  await expect(quiet).toContainText('coffee');
});

test('intent and stage come from the model, filter the list, and a person sets them by hand', async ({ page, openAs }) => {
  await openAs('visibility', prompts);
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await filtersOf(page).getByLabel('Intent').selectOption('Learn');
  await expect(table.locator('tbody tr')).toHaveCount(1);
  await expect(table.getByRole('row', { name: /gift cards/ })).toContainText('Learn');
  await expect(page).toHaveURL(/intent=learn/);
  await filtersOf(page).getByLabel('Intent').selectOption('Every intent');
  await filtersOf(page).getByLabel('Stage').selectOption('Consideration');
  await expect(table.locator('tbody tr')).toHaveCount(5);
  await filtersOf(page).getByLabel('Stage').selectOption('Every stage');

  await table.getByRole('button', { name: 'Change the prompt: Best clam chowder in Maine' }).click();
  const changing = page.getByRole('dialog', { name: 'Change a prompt' });
  await expect(changing.getByLabel('Intent')).toHaveValue('auto');
  await changing.getByLabel('Intent').selectOption('Choose');
  await changing.getByLabel('Stage').selectOption('Decision');
  await changing.getByRole('button', { name: 'Save' }).click();
  await expect(table.getByRole('row', { name: /Best clam chowder in Maine/ })).toContainText('Choose · set by hand');

  await table.getByRole('button', { name: 'Change the prompt: Which cafes in Portland roast their own coffee?' }).click();
  await changing.getByLabel('Question').fill('Which cafes in Portland roast and sell their own beans?');
  await changing.getByRole('button', { name: 'Save' }).click();
  await expect(table.getByRole('row', { name: /their own beans/ })).toContainText('Not labelled yet');

  await table.getByRole('button', { name: 'Change the prompt: Best clam chowder in Maine' }).click();
  await expect(changing.getByLabel('Intent')).toHaveValue('choose');
  await changing.getByLabel('Question').fill('Best clam chowder near the Portland harbor');
  await changing.getByRole('button', { name: 'Save' }).click();
  const chowder = table.getByRole('row', { name: /chowder near the Portland harbor/ });
  await expect(chowder).toContainText('Choose · set by hand');

  await table.getByRole('button', { name: 'Change the prompt: Best clam chowder near the Portland harbor' }).click();
  await changing.getByLabel('Intent').selectOption('Labelled by the model');
  await changing.getByRole('button', { name: 'Save' }).click();
  await expect(chowder).toContainText('Not labelled yet');
  await expect(chowder).not.toContainText('Choose');
  await noSeriousFinding(page);
});

test('a prompt gets variants by hand and by translation, grouped under it and opened on demand', async ({ page, openAs }) => {
  await openAs('visibility', prompts);
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  const chowder = table.getByRole('row', { name: /Best clam chowder in Maine/ });
  const open = chowder.getByRole('button', { name: /(variants? of|Add a variant to) Best clam chowder in Maine$/ });
  await expect(open).toHaveText(/^Add a variant to/);
  await open.click();
  const dialog = page.getByRole('dialog', { name: 'Variants of a prompt' });
  await expect(dialog.getByText('No variants yet.')).toBeVisible();
  await dialog.getByLabel('Another wording').fill('Where is the best chowder in Maine?');
  await dialog.getByRole('button', { name: 'Add the variant' }).click();
  const variants = dialog.getByRole('list', { name: 'Variants of the prompt' }).getByRole('listitem');
  await expect(variants).toHaveCount(1);
  // The names of languages come from the browser, so they are matched as patterns.
  await expect(variants.first()).toContainText(/English \(en\) · US · Asked/);

  await expect(dialog.getByLabel('Translate into')).toHaveValue('de');
  await dialog.getByLabel('Translate into').fill('de, fr');
  await dialog.getByRole('button', { name: 'Translate', exact: true }).click();
  const drafts = dialog.getByRole('region', { name: 'Translations to read' });
  const german = drafts.getByLabel(/^German \(de\)$/);
  await expect(german).toHaveValue('Die beste Muschelsuppe in Maine');
  await expect(drafts.getByLabel(/^French \(fr\)$/)).toHaveValue('La meilleure chaudrée de palourdes du Maine');
  await german.fill('Wo gibt es die beste Muschelsuppe in Maine?');
  await drafts.getByRole('button', { name: /^Keep as a variant in German \(de\)$/ }).click();
  await expect(german).toHaveCount(0);
  await expect(variants).toHaveCount(2);
  await expect(variants.nth(1)).toContainText('Wo gibt es die beste Muschelsuppe in Maine?');
  await expect(variants.nth(1)).toContainText(/German \(de\) · DE · Asked · Translated/);
  await noSeriousFinding(page);
  await dialog.getByRole('button', { name: 'Done' }).click();

  await expect(open).toHaveText(/^2 variants of/);
  await expect(table.getByRole('row', { name: /Muschelsuppe/ })).toHaveCount(0);
  await filtersOf(page).getByLabel('Search').fill('muschelsuppe');
  await expect(table.locator('tbody tr')).toHaveCount(1);
  await expect(table.locator('tbody tr')).toContainText('Best clam chowder in Maine');
  await filtersOf(page).getByLabel('Search').fill('');

  await open.click();
  await dialog.getByRole('button', { name: 'Change the prompt: Where is the best chowder in Maine?' }).click();
  const changing = page.getByRole('dialog', { name: 'Change a prompt' });
  await expect(changing.getByLabel('Language')).toHaveValue('auto');
  await expect(changing.getByLabel('Variant of')).toHaveValue('5eedc0de-0000-4000-8000-000000000009');
  await changing.getByLabel('Variant of').selectOption('A prompt of its own');
  await changing.getByLabel('Language').selectOption('de');
  await changing.getByRole('button', { name: 'Save' }).click();
  await expect(open).toHaveText(/^1 variant of/);
  const alone = table.getByRole('row', { name: /Where is the best chowder in Maine/ });
  await expect(alone).toBeVisible();
  await expect(alone.getByRole('button', { name: /^Add a variant to/ })).toBeVisible();
});

test('suggestions come five at a time from a source, and only the chosen ones are added', async ({ page, openAs }) => {
  await openAs('visibility', prompts);
  await page.getByRole('button', { name: 'Suggest', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Suggest prompts' });
  await dialog.getByRole('button', { name: 'Suggest', exact: true }).click();
  const found = dialog.getByRole('region', { name: 'Suggestions' });
  await expect(found.getByRole('checkbox')).toHaveCount(5);
  await found.getByLabel('Cafes near the ferry terminal that open early').uncheck();
  await found.getByRole('button', { name: 'Add the chosen' }).click();
  await expect(found.getByRole('status')).toHaveText('4 added');
  await expect(found.getByRole('checkbox')).toHaveCount(1);

  await dialog.getByRole('button', { name: 'Suggest five more' }).click();
  await expect(found.getByRole('checkbox')).toHaveCount(5);
  await expect(found.getByLabel('Which Portland cafes bake their own pastries?')).toHaveCount(0);
  await expect(found.getByLabel('Cafes near the ferry terminal that open early')).toBeChecked();

  await dialog.getByLabel('Start from').selectOption('A keyword list');
  await dialog.getByLabel('Keywords, one a line').fill('oat milk lattes\nwatching the boats');
  await dialog.getByRole('button', { name: 'Suggest five more' }).click();
  await expect(found.getByRole('checkbox')).toHaveCount(2);
  await expect(found.getByLabel('Which cafe near the harbor is best for oat milk lattes?')).toBeChecked();
  await dialog.getByLabel('Start from').selectOption('The competitors');
  await dialog.getByRole('button', { name: 'Suggest five more' }).click();
  await expect(dialog.getByText('Add a competitor first.')).toBeVisible();
  await noSeriousFinding(page);
  await dialog.getByRole('button', { name: 'Done' }).click();

  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await expect(table.getByRole('row', { name: /bake their own pastries/ })).toBeVisible();
  await expect(table.getByRole('row', { name: /ferry terminal/ })).toHaveCount(0);
});

test('a prompt opens with its rough volume and the phrases it comes from, or says why there is none', async ({ page, openAs }) => {
  await openAs('visibility', prompts);
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await table.getByRole('button', { name: 'Change the prompt: Best clam chowder in Maine' }).click();
  const changing = page.getByRole('dialog', { name: 'Change a prompt' });
  const volume = changing.getByRole('region', { name: 'Rough volume' });
  await expect(volume.getByText(/^44 to 475 asks a month$/)).toBeVisible();
  await volume.getByText('How it is worked out').click();
  await expect(volume.getByText(/^A rough range, never a measure: from 5%/)).toBeVisible();
  const phrases = volume.getByRole('listitem');
  await expect(phrases).toHaveCount(2);
  await expect(phrases.first()).toContainText('clam chowder maine');
  await expect(phrases.first()).toContainText(/1,900 searches a month · the prompt holds its words/);
  await expect(volume.getByText(/^From keyword research by made-up-keywords, Nov 9, 2026$/)).toBeVisible();
  await noSeriousFinding(page);
  await changing.getByRole('button', { name: 'Cancel' }).click();

  await table.getByRole('button', { name: 'Change the prompt: Where to buy gift cards for a local cafe' }).click();
  const other = changing.getByRole('region', { name: 'Rough volume' });
  await expect(other).toContainText(/No phrase of the newest keyword research matches this prompt/);
  await expect(other.getByText(/asks a month/)).toHaveCount(0);
});

const engines = '/projects/harbor-cafe/visibility/engines';

test('the engines page shows the monthly price of a choice before saving, then saves it', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', engines);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Engines');
  await expect(openTab(page)).toHaveText(['Engines']);
  const cost = page.getByRole('region', { name: 'What tracking costs a month' });
  await expect(cost.getByText('About $21.12 a month')).toBeVisible();
  await expect(cost.getByText('1,320 samples a month: 11 prompts asked on 2 engines.')).toBeVisible();
  await expect(cost.getByText('The judge adds $0.001 to each answer.')).toBeVisible();
  await expect(page.getByText('No sample starts past the monthly ceiling', { exact: false })).toBeVisible();
  const table = page.getByRole('table', { name: 'Answer engines of the project' });
  const search = table.getByRole('row', { name: /Made-up model with search/ });
  await expect(search).toContainText('$0.020 at once, $0.008 in the slow queue');
  await expect(search).toContainText('Asks from US, GB. DE from its default place.');
  await expect(page.getByRole('button', { name: 'Save the engines' })).toBeDisabled();

  await search.getByRole('checkbox', { name: 'Made-up model with search' }).check();
  await expect(cost.getByText('About $30.03 a month')).toBeVisible();
  await expect(cost.getByText('Not saved yet. The price above is for the choice on this page.')).toBeVisible();
  await page.getByLabel('Samples a day of Made-up app').fill('2');
  await page.getByLabel('Samples a day of Made-up app').press('Tab');
  await expect(cost.getByText('About $40.26 a month')).toBeVisible();
  await expect(cost.getByText('2,640 samples a month: 11 prompts asked on 3 engines.')).toBeVisible();
  await expect(cost.getByText('Asking every prompt once now costs $0.693.')).toBeVisible();
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('engines-not-saved.png'));

  await page.getByRole('button', { name: 'Save the engines' }).click();
  await expect(cost.getByText('Not saved yet.', { exact: false })).toHaveCount(0);
  await expect(cost.getByText('About $40.26 a month')).toBeVisible();
  await page.reload();
  await expect(page.getByRole('region', { name: 'What tracking costs a month' }).getByText('About $40.26 a month')).toBeVisible();
  await expect(page.getByLabel('Samples a day of Made-up app')).toHaveValue('2');
});

test('the engines page shows how often each engine refused and when it did not know the brand', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', engines);
  const table = page.getByRole('table', { name: 'Answer engines of the project' });
  await expect(table.getByRole('columnheader', { name: 'Last 30 days' })).toBeVisible();
  const rows = table.getByRole('row');
  const model = rows.filter({ hasText: 'Made-up model' }).filter({ hasNotText: 'with search' });
  await expect(model).toContainText('50% refused');
  await expect(model).toContainText('1 of 2 answers');
  await expect(model).not.toContainText('did not know the brand');
  const app = rows.filter({ hasText: 'Made-up app' });
  await expect(app).toContainText('0% refused');
  await expect(app).toContainText('0 of 1 answer');
  await expect(app).toContainText('1 answer did not know the brand');
  await expect(rows.filter({ hasText: 'Made-up model with search' })).toContainText('No answers yet');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('engines-refusals.png'));
});

test('the engines page shows the status of each saved route, a failing one in red', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', engines);
  const status = page.getByRole('region', { name: 'Route status, last 24 hours' });
  await expect(status.getByRole('definition')).toHaveText(['0', '1', '0', '0', '0']);
  const table = status.getByRole('table', { name: 'The status of each saved engine over the last 24 hours' });
  await expect(table.getByRole('columnheader')).toHaveText(['Engine', 'Status', 'Answered', 'Failed', 'Late', 'Median time', 'Searches']);
  const rows = table.locator('tbody tr');
  await expect(rows).toHaveCount(2);
  const model = rows.filter({ hasText: 'Made-up model' });
  await expect(model).toContainText(/Working\s*2\s*1\s*0\s*7 s\s*Not offered/);
  const app = rows.filter({ hasText: 'Made-up app' });
  await expect(app).toContainText('Failing');
  await expect(app).toContainText('2 failures in a row, last at Nov 20, 2026, 8:20 AM');
  const red = await app.getByText('Failing').evaluate((found) => getComputedStyle(found).color);
  const calm = await model.getByText('Working').evaluate((found) => getComputedStyle(found).color);
  expect(red).not.toBe(calm);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('engines-route-status.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('engines-route-status-dark.png'));
});

test("the route status shows the operator's daily test of each route", async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility-tested', engines);
  const status = page.getByRole('region', { name: 'Route status, last 24 hours' });
  const table = status.getByRole('table', { name: 'The status of each saved engine over the last 24 hours' });
  await expect(table.getByRole('columnheader')).toHaveText(['Engine', 'Status', 'Daily test', 'Answered', 'Failed', 'Late', 'Median time', 'Searches']);
  const rows = table.locator('tbody tr');
  const model = rows.filter({ hasText: 'Made-up model' });
  await expect(model.getByRole('cell').nth(2)).toHaveText(/^Answered\s*In 7 s, at Nov 20, 2026, 7:00 AM$/);
  const app = rows.filter({ hasText: 'Made-up app' });
  await expect(app.getByRole('cell').nth(2)).toHaveText(/^Failed\s*unavailable, at Nov 20, 2026, 7:00 AM$/);
  const failed = await app.getByText('Failed', { exact: true }).evaluate((found) => getComputedStyle(found).color);
  const answered = await model.getByText('Answered', { exact: true }).evaluate((found) => getComputedStyle(found).color);
  expect(failed).not.toBe(answered);
  await expect(status.getByText("The daily test asks each route one question a day with the operator's account.", { exact: false })).toBeVisible();
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('engines-daily-test.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('engines-daily-test-dark.png'));
});

test('a late engine shows above every page of the section until it answers again', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility-late', engines);
  const notices = page.getByRole('region', { name: 'What needs attention' });
  const late = notices.getByText('Made-up app is late: no answer since Nov 20, 2026, 6:00 AM');
  await expect(late).toBeVisible();
  const status = page.getByRole('region', { name: 'Route status, last 24 hours' });
  await expect(status.locator('tbody tr').filter({ hasText: 'Made-up app' })).toContainText('Failing');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('notice-late-engines.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('notice-late-engines-dark.png'));
  await page.emulateMedia({ colorScheme: 'light' });

  await expect(notices.getByRole('link', { name: 'See the route status' })).toHaveCount(0);

  await rowOf(page).getByRole('link', { name: 'Prompts' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Prompts');
  await expect(late).toBeVisible();
  await expect(notices.getByRole('link', { name: 'See the route status' })).toHaveAttribute('href', /\/visibility\/engines$/);
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await table.getByRole('button', { name: 'Run now: Best breakfast spot near the harbor in Portland' }).click();
  const dialog = page.getByRole('dialog', { name: 'Run a prompt now' });
  await dialog.getByRole('button', { name: 'Ask now for $0.042' }).click();
  await expect(dialog.getByRole('status')).toHaveText('Asked 2 engines for $0.042. Their answers come within minutes.');
  await expect(notices).toHaveCount(0);
  await capture(page, problems, testInfo.outputPath('notice-late-gone.png'));
});

test('checks paused at the monthly ceiling show the amounts and lead to the cost', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility-ceiling', engines);
  const notices = page.getByRole('region', { name: 'What needs attention' });
  await expect(notices.getByText('Checks paused at the monthly ceiling: $24.97 of $25.00 spent in November 2026')).toBeVisible();
  await expect(notices.getByText('is late', { exact: false })).toHaveCount(0);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('notice-ceiling-engines.png'));
  await notices.getByRole('link', { name: 'See the cost' }).click();
  await expect(openTab(page)).toHaveText(['Cost']);
  await expect(notices).toBeVisible();
  await expect(notices.getByRole('link', { name: 'See the cost' })).toHaveCount(0);
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('notice-ceiling-cost-dark.png'));
});

test('run now on a prompt shows the price, asks, and adds one slot per engine', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', prompts);
  const table = page.getByRole('table', { name: 'Prompts of the project' });
  await table.getByRole('button', { name: 'Run now: Best breakfast spot near the harbor in Portland' }).click();
  const dialog = page.getByRole('dialog', { name: 'Run a prompt now' });
  const price = dialog.getByRole('region', { name: 'Price of the run' });
  const engines = price.getByRole('listitem');
  await expect(engines).toHaveCount(2);
  await expect(engines.nth(0)).toHaveText(/Made-up model\s*\$0\.010/);
  await expect(engines.nth(1)).toHaveText(/Made-up app\s*\$0\.030 · from its default place/);
  await expect(price.getByText('The judge reads each answer for $0.001.')).toBeVisible();
  await expect(price.getByText('2 engines ask it for $0.042 in all.')).toBeVisible();
  await expect(price.getByText("$24.94 is left under this month's ceiling.")).toBeVisible();
  const samples = dialog.getByRole('table', { name: 'Samples of this prompt' });
  await expect(samples.locator('tbody tr')).toHaveCount(5);
  await expect(samples.getByRole('columnheader')).toHaveText(['Due', 'Engine', 'State', 'Estimate', 'Reported']);
  await expect(samples.locator('tbody tr').nth(0)).toContainText(/Made-up model\s*Answered\s*\$0\.010\s*\$0\.0094/);
  await expect(samples.locator('tbody tr').nth(3)).toContainText(/Failed\s*\$0\.010$/);
  await expect(samples.locator('tbody tr').last()).toContainText('Skipped: no key');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('run-now-price.png'));

  await dialog.getByRole('button', { name: 'Ask now for $0.042' }).click();
  await expect(dialog.getByRole('status')).toHaveText('Asked 2 engines for $0.042. Their answers come within minutes.');
  await expect(samples.locator('tbody tr')).toHaveCount(7);
  await capture(page, problems, testInfo.outputPath('run-now-asked.png'));
  await expect(samples.locator('tbody tr').nth(0)).toContainText(/Made-up model\s*Waiting\s*\$0\.010/);
  await expect(samples.locator('tbody tr').nth(1)).toContainText(/Made-up app\s*Waiting\s*\$0\.030/);
  await dialog.getByRole('button', { name: 'Done' }).click();
  await expect(dialog).toHaveCount(0);

  await table.getByRole('button', { name: 'Run now: Best breakfast spot near the harbor in Portland' }).click();
  await expect(price.getByRole('listitem').first()).toContainText('It asks this prompt within minutes anyway; its answer is on the way.');
  await expect(dialog.getByRole('button', { name: 'Ask now for $0.000' })).toBeDisabled();
});

const cost = '/projects/harbor-cafe/visibility/cost';

test('the cost page shows each prompt on each engine and the model calls of a month', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', cost);
  await expect(openTab(page)).toHaveText(['Cost']);
  const month = page.getByRole('region', { name: 'What the month cost' });
  await expect(month.getByText('$0.0597 spent in November 2026')).toBeVisible();
  await expect(month.getByText('$0.0567 for samples and $0.003 for model calls.')).toBeVisible();
  await expect(page.getByLabel(/^Month/)).toHaveValue('2026-11');
  const samples = page.getByRole('table', { name: 'Cost of each prompt on each engine' });
  await expect(samples.getByRole('columnheader')).toHaveText(['Prompt', 'Engine', 'Samples', 'Estimate', 'Reported', 'Counted']);
  const rows = samples.locator('tbody tr');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText(/Best breakfast spot near the harbor in Portland\s*Made-up model\s*3\s*\$0\.030\s*\$0\.0192 for 2 samples\s*\$0\.0292/);
  await expect(rows.nth(1)).toContainText(/Made-up app\s*1\s*\$0\.030\s*\$0\.0275\s*\$0\.0275/);
  const calls = page.getByRole('table', { name: 'Model calls of the month by kind' });
  await expect(calls.locator('tbody tr')).toHaveText([/Judge readings\s*3\s*\$0\.003/]);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('cost-page.png'));

  await page.getByLabel(/^Month/).selectOption('2026-10');
  await expect(month.getByText('$0.000 spent in October 2026')).toBeVisible();
  await expect(page.getByText('No sample was asked in this month.')).toBeVisible();
  await expect(page.getByText('No model call was made in this month.')).toBeVisible();
  await page.getByLabel(/^Month/).selectOption('2026-11');
  await expect(rows).toHaveCount(2);
});

test('the engines page shows what a project imports, starts an import and stops one', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/engines');
  const imports = page.getByRole('region', { name: 'Imported answers' });
  const list = imports.getByRole('table', { name: 'Sources this project imports from' });
  const rows = list.locator('tbody tr');
  await expect(rows).toHaveCount(1);
  await expect(rows.nth(0)).toContainText(/Answers from Pinler\s*harbor-cafe-live\s*1,840 answers\s*Up to date\s*Read to its end on Nov 10, 2026/);
  const start = imports.getByRole('button', { name: 'Start the import' });
  await expect(start).toBeDisabled();
  await imports.getByLabel('Source', { exact: true }).selectOption('Answers from an export');
  await imports.getByLabel('Project there').fill('  harbor-cafe-2025 ');
  await start.click();
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(1)).toContainText(/Answers from an export\s*harbor-cafe-2025\s*0 answers\s*Waiting/);
  await expect(imports.getByLabel('Project there')).toHaveValue('');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('engines-imports.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('engines-imports-dark.png'));

  await imports.getByLabel('Project there').fill('harbor-cafe-2025');
  await start.click();
  await expect(imports.getByRole('alert')).toHaveText('The project imports this project of the source already.');
  await imports.getByRole('button', { name: 'Stop importing harbor-cafe-2025 from Answers from an export' }).click();
  await expect(rows).toHaveCount(1);
});

const settings = '/projects/harbor-cafe/visibility/settings';

test('tracking is paused and resumed in the settings, and every page of the section says so', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', settings);
  const tracking = page.getByRole('region', { name: 'Tracking', exact: true });
  await expect(tracking.getByText('The engines of this project are asked on their schedule.')).toBeVisible();
  const notices = page.getByRole('region', { name: 'What needs attention' });
  await expect(notices).toHaveCount(0);
  await tracking.getByRole('button', { name: 'Pause tracking' }).click();
  await expect(tracking.getByText(/^Paused since .+ No engine is asked, no answer is read by a model, and nothing is spent\.$/)).toBeVisible();
  await expect(notices.getByText(/^Tracking is paused since /)).toBeVisible();
  await expect(notices.getByRole('link')).toHaveCount(0);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('settings-paused.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('settings-paused-dark.png'));

  await rowOf(page).getByRole('link', { name: 'Prompts' }).click();
  await page.getByRole('button', { name: 'Run now: Best breakfast spot near the harbor in Portland' }).click();
  const dialog = page.getByRole('dialog', { name: 'Run a prompt now' });
  await expect(dialog.getByRole('alert')).toHaveText('This project is paused, so nothing is asked. Resume it first.');
  await expect(dialog.getByRole('button', { name: /^Ask now/ })).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Close' }).click();
  await openRare(page, 'Engines');
  await expect(notices.getByText(/^Tracking is paused since /)).toBeVisible();
  await notices.getByRole('link', { name: 'Resume in the settings' }).click();
  await tracking.getByRole('button', { name: 'Resume tracking' }).click();
  await expect(tracking.getByText('The engines of this project are asked on their schedule.')).toBeVisible();
  await expect(notices).toHaveCount(0);
});

test('the stored answers leave as one file, and all of it is deleted once the domain is written', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', settings);
  const stored = page.getByRole('region', { name: 'Stored answers', exact: true });
  await expect(stored.getByText(/^This project keeps \d+ answers and 12 prompts\.$/)).toBeVisible();
  const answers = Number(/keeps (\d+)/.exec((await stored.textContent()) ?? '')?.[1]);
  await stored.scrollIntoViewIfNeeded();
  await capture(page, problems, testInfo.outputPath('settings-stored.png'));
  const downloading = page.waitForEvent('download');
  await stored.getByRole('button', { name: 'Export the answers' }).click();
  const file = await downloading;
  expect(file.suggestedFilename()).toMatch(/^answers-harbor-cafe\.example\.com-\d{4}-\d{2}-\d{2}\.jsonl$/);
  const lines = readFileSync(await file.path(), 'utf8').trim().split('\n');
  expect(lines).toHaveLength(answers);
  const times = lines.map((line) => JSON.parse(line).asked_at);
  expect(times).toEqual(times.toSorted());

  await stored.getByRole('button', { name: 'Delete everything' }).click();
  const dialog = page.getByRole('dialog', { name: 'Delete everything this project tracked?' });
  await expect(dialog.getByText(/^It removes \d+ answers and 12 prompts, and every figure made from them\. It cannot be undone\.$/)).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Export the answers' })).toBeVisible();
  const confirm = dialog.getByLabel('Write harbor-cafe.example.com to confirm');
  await confirm.fill('harbor');
  await dialog.getByRole('button', { name: 'Delete everything' }).click();
  await expect(confirm).toHaveAccessibleDescription('Write the domain of the project to delete what it tracked.');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('settings-delete.png'));
  await confirm.fill('harbor-cafe.example.com');
  await dialog.getByRole('button', { name: 'Delete everything' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(stored.getByRole('status')).toHaveText(/^Deleting \d+ answers and 12 prompts\. It takes a few minutes, and you can leave this page\.$/);
  await expect(stored.getByText('This project keeps no prompts and no answers yet.')).toBeVisible({ timeout: 15_000 });
  await expect(stored.getByRole('button')).toHaveCount(0);

  await openRare(page, 'Cost');
  await expect(page.getByText(/Samples deleted since cost \$/)).toBeVisible();
});

test('a project keeps everything until its owner chooses months and sees first which answers would leave', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', settings);
  const keeping = page.getByRole('region', { name: 'How long answers are kept', exact: true });
  await expect(keeping.getByText('This project keeps every answer.')).toBeVisible();
  const choice = keeping.getByLabel('Keep each answer');
  await expect(choice.getByRole('option')).toHaveText(['Always: keep everything', 'For 13 months, our proposal', 'For another number of months']);
  const save = keeping.getByRole('button', { name: 'Save', exact: true });
  await expect(save).toBeDisabled();
  const notices = page.getByRole('region', { name: 'What needs attention' });
  await expect(notices).toHaveCount(0);

  await choice.selectOption('proposed');
  await expect(keeping.getByRole('status')).toHaveText('1,550 answers up to Oct 31, 2025 would leave on Dec 5, 2026. Export them below before then if you want to keep them.');
  await noSeriousFinding(page);
  await keeping.scrollIntoViewIfNeeded();
  await capture(page, problems, testInfo.outputPath('settings-keeping.png'));
  await save.click();
  await expect(keeping.getByText('This project keeps each answer for 13 months.')).toBeVisible();
  const told = '1,550 answers up to Oct 31, 2025 leave on Dec 5, 2026, as they were kept for the months chosen. Export them before then if you want to keep them.';
  await expect(notices.getByText(told)).toBeVisible();

  await choice.selectOption('other');
  const months = keeping.getByLabel('Months', { exact: true });
  await months.fill('0');
  await expect(keeping.getByText('Write a whole number from 1 to 1,200.')).toBeVisible();
  await expect(save).toBeDisabled();
  await months.fill('24');
  await expect(keeping.getByRole('status')).toHaveText('Every answer there is now stays.');
  await save.click();
  await expect(keeping.getByText('This project keeps each answer for 24 months.')).toBeVisible();
  await expect(notices).toHaveCount(0);
});

test('every page says which answers leave, also of a paused project, and an owner can keep them', async ({ page, openAs }) => {
  await openAs('visibility-leaving', '/projects/harbor-cafe/visibility/prompts');
  const notices = page.getByRole('region', { name: 'What needs attention' });
  const told = notices.getByText(/^1,840 answers up to Oct 31, 2025 leave on Nov 30, 2026/);
  await expect(told).toBeVisible();
  for (const name of ['Engines', 'Cost'] as const) {
    await openRare(page, name);
    await expect(told).toBeVisible();
  }
  await notices.getByRole('link', { name: 'See how long answers are kept' }).click();
  await page.getByRole('button', { name: 'Pause tracking' }).click();
  await expect(notices.getByText(/^Tracking is paused since/)).toBeVisible();
  await expect(told).toBeVisible();
  const keeping = page.getByRole('region', { name: 'How long answers are kept', exact: true });
  await expect(keeping.getByText('The answers up to Sep 30, 2025 have left.')).toBeVisible();
  await keeping.getByLabel('Keep each answer').selectOption('everything');
  await expect(keeping.getByText('No answer is ever removed.')).toBeVisible();
  await keeping.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(keeping.getByText('This project keeps every answer.')).toBeVisible();
  await expect(told).toHaveCount(0);

  await openRare(page, 'Engines');
  await expect(page.getByText('Answers asked up to Sep 30, 2025 stay out, because this project removed its own up to that day.')).toBeVisible();
});

test('a member who is no owner reads how long answers are kept and cannot change it', async ({ page, openAs }) => {
  await openAs('visibility-member', settings);
  const keeping = page.getByRole('region', { name: 'How long answers are kept', exact: true });
  await expect(keeping.getByText('This project keeps every answer.')).toBeVisible();
  await expect(keeping.getByText('Only owners of the workspace choose how long answers are kept.')).toBeVisible();
  await expect(keeping.getByRole('combobox')).toHaveCount(0);
  await expect(keeping.getByRole('button')).toHaveCount(0);
});

test('the deletion waits for the export beside it, names the imports that go, and a short file says so', async ({ page, openAs }) => {
  await openAs('visibility', settings);
  const stored = page.getByRole('region', { name: 'Stored answers', exact: true });
  await stored.getByRole('button', { name: 'Delete everything' }).click();
  const dialog = page.getByRole('dialog', { name: 'Delete everything this project tracked?' });
  await expect(dialog.getByText(/^Its imports stop, and the answers they brought go too: harbor-cafe-live from Answers from Pinler\. The sources keep their own\.$/)).toBeVisible();
  let goOn = () => {};
  const waits = new Promise<void>((resolve) => {
    goOn = resolve;
  });
  // One answer less than was counted, as after a deletion that began between two pages.
  await page.route('**/visibility/export?*', async (route) => {
    await waits;
    const response = await route.fetch();
    const found = await response.json();
    await route.fulfill({ response, json: { ...found, lines: found.next ? found.lines : found.lines.slice(1) } });
  });
  const downloading = page.waitForEvent('download');
  await dialog.getByRole('button', { name: 'Export the answers' }).click();
  await expect(dialog.getByRole('button', { name: 'Delete everything' })).toBeDisabled();
  goOn();
  await downloading;
  await expect(dialog.getByRole('status')).toHaveText(/^The file holds \d+ answers, and \d+ were counted before it\. Export them again if some are missing\.$/);
  await expect(dialog.getByRole('button', { name: 'Delete everything' })).toBeEnabled();
  await noSeriousFinding(page);
});

test('a member who is no owner exports the stored answers and cannot delete them', async ({ page, openAs }) => {
  await openAs('visibility-member', settings);
  const stored = page.getByRole('region', { name: 'Stored answers', exact: true });
  await expect(stored.getByRole('button', { name: 'Export the answers' })).toBeEnabled();
  await expect(stored.getByText('Only owners of the workspace delete what is stored.')).toBeVisible();
  await expect(stored.getByRole('button', { name: 'Delete everything' })).toHaveCount(0);
});

test('the overview shows four figures with how sure they are, and calls a change only what is one', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Visibility in answers');
  const figures = page.getByRole('region', { name: 'Figures of Harbor Cafe' });
  const visibility = figures.getByRole('group', { name: 'Visibility' });
  await expect(visibility).toContainText(/55%/);
  await expect(visibility).toContainText('Up 7.0 points from the 30 days before');
  await expect(visibility).toContainText(/Between 5\d% and 5\d%/);
  await expect(visibility).toContainText('1,320 answers, 22 pairs');
  await expect(figures.getByRole('group', { name: 'Share of voice' })).toContainText('No clear change from the 30 days before');
  await expect(figures.getByRole('group', { name: 'Position' })).toContainText('Down 0.3 from the 30 days before');
  await expect(figures.getByRole('group', { name: 'Tone' })).toContainText('Down 6.0 points from the 30 days before');
  const parts = page.getByRole('table', { name: 'Where the changes come from' });
  await expect(parts.getByRole('columnheader')).toHaveText(['Part of the change', 'Visibility', 'Position', 'Tone']);
  const told = await parts.locator('tbody tr').evaluateAll((rows) => rows.map((row) => [...row.querySelectorAll('td')].map((cell) => Number((cell.textContent ?? '').replace('−', '-')))));
  expect(told).toHaveLength(5);
  await expect(page.getByRole('region', { name: 'Where the changes come from' })).toContainText('Each figure is rounded, so the parts can be 0.1 or 0.2 off the whole change.');
  for (const figure of [0, 1, 2]) {
    const sum = told.slice(0, 4).reduce((total, row) => total + (row[figure] ?? 0), 0);
    expect(Math.abs(sum - (told[4]?.[figure] ?? 0))).toBeLessThan(0.21);
  }
  const chart = page.getByRole('figure', { name: 'Visibility' });
  await expect(chart.getByText(/On 1 day some pairs were not asked and keep their last answers/)).toBeVisible();
  const companies = page.getByRole('table', { name: 'Companies' });
  await expect(companies.locator('tbody tr')).toHaveCount(6);
  await expect(companies.locator('tbody tr').nth(0)).toContainText(/Harbor Cafe · your brand\s*55%/);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('overview.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('overview-dark.png'));
});

test('the filters of the overview narrow every figure and stay in the address, and few answers read grey without an arrow', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility');
  const filters = page.getByRole('search', { name: 'Filter the figures' });
  const visibility = page.getByRole('group', { name: 'Visibility' });
  await expect(visibility).toContainText('1,320 answers');
  await filters.getByLabel('Engine').selectOption('Made-up app');
  await expect(visibility).toContainText(/48%/);
  await expect(visibility).toContainText('330 answers, 11 pairs');
  await filters.getByLabel('Tag').selectOption('catering');
  await filters.getByLabel('Period').selectOption('Last 7 days');
  await expect(visibility).toContainText('Few answers, too few to compare');
  await expect(visibility.locator('svg')).toHaveCount(0);
  await expect(page).toHaveURL(/\/visibility\?(?=.*engine=made-up-app)(?=.*tag=catering)(?=.*days=7)/);
  await expect(page.getByRole('region', { name: 'Where the changes come from' })).toHaveCount(0);
  await expect(page.getByText('1 day of this period is still to be counted, so these figures may change.')).toBeVisible();
  await capture(page, problems, testInfo.outputPath('overview-few.png'));
  const address = page.url();
  await page.goto('about:blank');
  await page.goto(address);
  await expect(visibility).toContainText('Few answers, too few to compare');
  await expect(filters.getByLabel('Engine')).toHaveValue('made-up-app');
  await filters.getByRole('button', { name: 'Clear the filters' }).click();
  await expect(visibility).toContainText('308 answers, 22 pairs');
  await filters.getByLabel('Period').selectOption('Last 52 weeks');
  await expect(page.getByRole('figure', { name: 'Visibility' }).getByText(/a point a week/)).toBeVisible();
  await page.getByLabel('Shows').selectOption('Tone');
  await expect(page.getByRole('heading', { level: 2, name: 'Tone' })).toBeVisible();
  await expect(page).toHaveURL(/measure=tone/);
});

test('a drag over the trend shows only those days, in the address and in the filter', async ({ page, openAs }) => {
  // The days of the made-up answers end here, and the page counts back from today.
  await page.clock.setFixedTime(new Date('2026-11-20T09:00:00Z'));
  await openAs('visibility', '/projects/harbor-cafe/visibility');
  const chart = page.getByRole('slider', { name: 'Visibility' });
  await chart.scrollIntoViewIfNeeded();
  await expect(page.getByRole('figure', { name: 'Visibility' })).toContainText('A sign below the plot marks when names, domains or the judge changed.');
  await chart.press('End');
  for (let day = 0; day < 9; day += 1) await chart.press('ArrowLeft');
  await expect(chart).toHaveAttribute('aria-valuetext', /Tracked names changed$/);
  const box = await chart.boundingBox();
  if (!box) throw new Error('The chart has no box.');
  await page.mouse.move(box.x + box.width * 0.3, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.6, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
  await expect(page).toHaveURL(/from=2026-1\d-\d\d&to=2026-11-\d\d/);
  const filter = page.getByRole('search', { name: 'Filter the figures' });
  const from = new URL(page.url()).searchParams.get('from') ?? '';
  await expect(filter.getByLabel('From')).toHaveValue(from);
  await page.reload();
  await expect(filter.getByLabel('From')).toHaveValue(from);
  // What the field holds after the first digit of a year, and a day nobody was asked on yet.
  const shown = page.url();
  for (const day of ['0002-11-15', '2026-12-24']) {
    await filter.getByLabel('To', { exact: true }).fill(day);
    await expect(filter.getByLabel('From')).toHaveValue(from);
    expect(page.url()).toBe(shown);
  }
  await filter.getByLabel('To', { exact: true }).blur();
  await expect(filter.getByLabel('To', { exact: true })).toHaveValue(new URL(shown).searchParams.get('to') ?? '');
  await filter.getByLabel('To', { exact: true }).fill('2026-11-15');
  await expect(page).toHaveURL(new RegExp(`from=${from}&to=2026-11-15`));
  await filter.getByLabel('Period').selectOption('Last 90 days');
  await expect(page).toHaveURL(/days=90/);
  await expect(filter.getByLabel('From')).toHaveCount(0);
  await filter.getByLabel('Period').selectOption('Last 52 weeks');
  await expect(page.getByRole('figure', { name: 'Visibility' }).getByText(/a point a week/)).toBeVisible();
  await chart.press('End');
  await chart.press('Shift+ArrowLeft');
  await chart.press('Enter');
  // The week began on Monday the 16th, and today is its Friday.
  await expect(page).toHaveURL(/from=2026-11-09&to=2026-11-20/);
});

test('the breakdown shows the brand prompt by prompt or by topic, in an order kept in the address', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/breakdown');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Prompts and topics');
  const rows = page.getByRole('region', { name: 'Prompts', exact: true }).getByRole('listitem');
  await expect(rows).toHaveCount(11);
  const share = async () => (await rows.locator('strong').allTextContents()).map((one) => Number.parseFloat(one));
  const most = await share();
  expect(most).toEqual(most.toSorted((one, other) => other - one));
  await expect(rows.last()).toContainText('No answer was read for your brand');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('breakdown.png'));
  const choices = page.getByRole('search', { name: 'Choose the rows' });
  await choices.getByLabel('Order').selectOption('Least visible first');
  await expect(page).toHaveURL(/order=least/);
  await expect.poll(share).toEqual(most.toSorted((one, other) => one - other));
  await expect(rows.last()).toContainText('No answer was read for your brand');
  await choices.getByLabel('Rows').selectOption('Topics');
  const topics = page.getByRole('region', { name: 'Topics', exact: true });
  await expect(topics.getByRole('link', { name: 'catering' })).toBeVisible();
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('breakdown-topics-dark.png'));
  const filters = page.getByRole('search', { name: 'Filter the figures' });
  await filters.getByLabel('Engine').selectOption('Made-up app');
  await filters.getByLabel('Brand').selectOption('Unbranded');
  await expect(page).toHaveURL(/(?=.*engine=made-up-app)(?=.*branded=no)/);
  const topic = topics.getByRole('listitem').filter({ has: page.getByRole('link', { name: 'catering' }) });
  await expect(topic).toContainText(/Answers\s*30/);
  await topic.getByRole('link').click();
  await expect(page).toHaveURL(/\/visibility\?(?=.*days=30)(?=.*engine=made-up-app)(?=.*tag=catering)(?=.*branded=no)/);
  await expect(filters.getByLabel('Tag')).toHaveValue('catering');
  await expect(filters.getByLabel('Engine')).toHaveValue('made-up-app');
  await expect(page.getByRole('group', { name: 'Visibility' })).toContainText('30 answers, 1 pair');
});

test('a prompt of the breakdown opens the overview of that prompt alone, and a persona narrows it to its prompts', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/breakdown');
  const first = page.getByRole('region', { name: 'Prompts', exact: true }).getByRole('listitem').first().getByRole('link');
  const question = (await first.textContent()) ?? '';
  await first.click();
  await expect(page).toHaveURL(/\/visibility\?days=30&prompt=[0-9a-f-]{36}$/);
  const filters = page.getByRole('search', { name: 'Filter the figures' });
  await expect(filters.getByRole('combobox', { name: 'Prompt', exact: true }).locator('option:checked')).toHaveText(question);
  const visibility = page.getByRole('group', { name: 'Visibility' });
  await expect(visibility).toContainText('120 answers, 2 pairs');
  await capture(page, problems, testInfo.outputPath('overview-one-prompt.png'));
  await filters.getByRole('button', { name: 'Clear the filters' }).click();
  await expect(visibility).toContainText('1,320 answers');
  await filters.getByLabel('Persona').selectOption('Office manager');
  await expect(page).toHaveURL(/persona=[0-9a-f-]{36}/);
  await expect(visibility).toContainText('240 answers, 4 pairs');
});

test('a comment on a prompt is handed to somebody, told on the overview, and done', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility-team', '/projects/harbor-cafe/visibility');
  const latest = page.getByRole('region', { name: 'Latest comments' });
  await expect(latest.getByRole('listitem')).toHaveCount(1);
  await expect(latest).toContainText('Waits for Mara Lind, due Nov 24, 2026');
  await expect(latest.getByRole('button', { name: 'Take away' })).toHaveCount(1);
  await capture(page, problems, testInfo.outputPath('latest-comments.png'));
  await latest.getByRole('listitem').getByRole('link').click();
  await expect(page).toHaveURL(/\/visibility\?prompt=[0-9a-f-]{36}$/);
  const comments = page.getByRole('region', { name: 'Comments', exact: true });
  await comments.getByLabel('Write a comment').fill('Yes. I put it on the page of the harbor.');
  await comments.getByLabel('Hand it to').selectOption('Ines Costa');
  await comments.getByLabel('Due').fill('2026-11-27');
  await expect(comments.getByRole('checkbox')).toHaveCount(2);
  await comments.getByRole('checkbox', { name: 'Noah Berg' }).check();
  const fontOfThePage = await page.locator('body').evaluate((body) => getComputedStyle(body).fontFamily);
  await expect(comments.getByLabel('Write a comment')).toHaveCSS('font-family', fontOfThePage);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('comments-of-a-prompt.png'));
  await page.setViewportSize({ width: 375, height: 812 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('comments-of-a-prompt-phone-dark.png'));
  await comments.getByRole('button', { name: 'Add comment' }).click();
  await expect(comments.getByRole('listitem')).toHaveCount(2);
  await expect(comments.getByLabel('Write a comment')).toHaveValue('');
  const mine = comments.getByRole('listitem').first();
  await expect(mine).toContainText('Waits for Ines Costa, due Nov 27, 2026');
  await mine.getByRole('button', { name: 'Mark as done' }).click();
  await expect(mine).toContainText('Ines Costa, done Nov 20, 2026');
  await mine.getByRole('button', { name: 'Take away' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Take away' }).click();
  await expect(comments.getByRole('listitem')).toHaveCount(1);
});

test('an answer takes a comment, and without accounts there is nobody to ask', async ({ page, openAs }) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/answers');
  await page.getByRole('region', { name: 'Answers' }).getByRole('link').first().click();
  const comments = page.getByRole('region', { name: 'Comments', exact: true });
  await expect(comments).toContainText('Nobody wrote about this answer yet.');
  await expect(comments.getByLabel('Hand it to')).toHaveCount(0);
  await comments.getByLabel('Write a comment').fill('Slow at weekends: ask the kitchen.');
  await comments.getByRole('button', { name: 'Add comment' }).click();
  await expect(comments.getByRole('listitem')).toContainText('Without an account');
});

test('the sources page says which domains the answers cite, and a marked domain counts at once', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/sources');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Sources of the answers');
  const own = page.getByRole('group', { name: 'Citation share' });
  await expect(own).toContainText(/12%/);
  const domains = page.getByRole('region', { name: 'Cited domains' });
  await expect(domains.getByRole('row')).toHaveCount(6);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('sources.png'));
  await expect(domains.getByLabel(/^Company that /)).toHaveCount(0);
  await domains.getByRole('button', { name: 'reviews.example.com' }).click();
  await domains.getByLabel('Company that reviews.example.com belongs to').selectOption('Harbor Cafe');
  await expect(own).toContainText(/31%/);
  await expect(domains.getByRole('row', { name: /^reviews\.example\.com/ })).toContainText('Harbor Cafe');
  await domains.getByRole('button', { name: 'guides.example.com' }).click();
  await expect(domains.getByRole('link', { name: 'Breakfast in Portland, place by place' }).first()).toHaveAttribute('href', 'https://guides.example.com/breakfast-in-portland-place-by-place');
  await expect(domains.getByText('Published Sep 3, 2026 by Nora Pike')).toBeVisible();
  await expect(domains.getByText('The page is gone, checked Nov 19, 2026')).toBeVisible();
  await domains.getByRole('button', { name: 'harbor-cafe.example.com' }).click();
  await domains.getByLabel('Company that harbor-cafe.example.com belongs to').selectOption('Nobody tracked');
  await expect(domains.getByText('The site of the brand stays its own.')).toBeVisible();
  await expect(domains.getByLabel('Company that harbor-cafe.example.com belongs to')).toHaveValue(/0001$/);
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('sources-dark.png'));
});

test('the sources page says where the answers behind its days are no longer kept', async ({ page, openAs }) => {
  await openAs('visibility-leaving', '/projects/harbor-cafe/visibility/sources?from=2025-09-01&to=2025-09-30');
  await expect(page.getByRole('group', { name: 'Citation share' })).toContainText(/12%/);
  await expect(page.getByRole('group', { name: 'Answers that cite you' })).toContainText('These answers are no longer kept');
  await expect(page.getByText('so only domains are compared, not pages.')).toBeVisible();
  const fresh = page.getByRole('region', { name: 'New sources' });
  await expect(fresh.getByRole('listitem')).toHaveCount(1);
  await expect(fresh.getByRole('heading', { name: 'Pages' })).toHaveCount(0);
  await noSeriousFinding(page);
});

test('a page cited beside a competitor becomes a prospect in one step, with its prompt and the passage', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/sources');
  const pages = page.getByRole('region', { name: 'Pages to ask for a mention' });
  const first = pages.getByRole('listitem').first();
  await expect(first).toContainText('guides.example.com/where-to-eat-by-the-water');
  await expect(first).toContainText('Beside Tide Kitchen and Pier Nine, from 3 prompts');
  await expect(first.getByRole('blockquote')).toContainText('Tide Kitchen is the place most guides send a group to');
  await noSeriousFinding(page);
  await first.getByRole('button', { name: /^Add to prospects: https/ }).click();
  await expect(first.getByRole('status')).toContainText('It is among your prospects.');
  await capture(page, problems, testInfo.outputPath('to-ask.png'));
  await first.getByRole('link', { name: 'Open Mentions' }).click();
  await expect(page.getByText(/^Cited for ".+"\. The answer says: "Tide Kitchen is the place/)).toBeVisible();
});

test('the sources page lists the prompts that lead to competitors only, once a competitor has a domain', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/sources');
  const gaps = page.getByRole('region', { name: 'Prompts that lead to competitors only' });
  await expect(gaps.getByRole('listitem').first()).toContainText('Tide Kitchen 24 times');
  await expect(gaps.getByRole('listitem').first()).toContainText('tide-kitchen.example.com');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('gaps.png'));
  await page.getByRole('region', { name: 'Cited domains' }).getByRole('button', { name: 'tide-kitchen.example.com' }).click();
  const compared = page.waitForRequest((request) => request.url().includes('/sources/changes'));
  await page.getByLabel('Company that tide-kitchen.example.com belongs to').selectOption('Nobody tracked');
  await compared;
  await expect(gaps.getByText('No competitor has a domain yet.')).toBeVisible();
  await expect(gaps.getByRole('listitem')).toHaveCount(0);
});

test('the sources page names the sources that are new against the period before, and those no longer cited', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/sources');
  const fresh = page.getByRole('region', { name: 'New sources' });
  await expect(fresh.getByRole('listitem').first()).toContainText('local-eats.example.com');
  await expect(fresh.getByRole('listitem').first()).toContainText('Cited in 18 answers, from 4 prompts');
  await expect(fresh.getByRole('link', { name: 'Where locals have breakfast' })).toHaveAttribute('href', 'https://local-eats.example.com/where-locals-have-breakfast');
  const gone = page.getByRole('region', { name: 'No longer cited' });
  await expect(gone.getByRole('listitem').first()).toContainText('old-port-guide.example.com');
  await noSeriousFinding(page);
  const settled = page.getByRole('region', { name: 'How settled the sources are' });
  await expect(settled.getByRole('row')).toHaveCount(11);
  await expect(settled.getByRole('row').nth(1)).toContainText('Open, the sources change');
  await expect(settled.getByText('2 days compared, too few to say')).toHaveCount(0);
  await capture(page, problems, testInfo.outputPath('source-changes.png'));
  await settled.getByRole('button', { name: /^Show all \d+ prompts$/ }).click();
  await expect(settled.getByRole('row')).not.toHaveCount(11);
  await expect(settled.getByRole('row').last()).toContainText('2 days compared, too few to say');
});

test('the sources page lists the communities the answers cite, with their threads', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/sources');
  const communities = page.getByRole('region', { name: 'Communities and their threads' });
  const rows = communities.getByRole('row');
  await expect(rows).toHaveCount(4);
  await expect(rows.nth(1)).toContainText('r/portland');
  await expect(rows.nth(1)).toContainText('talk.example.com');
  await expect(rows.nth(1).getByRole('link', { name: 'Best breakfast near the ferry?' })).toHaveAttribute('href', 'https://talk.example.com/r/portland/comments/1/best-breakfast-near-the-ferry-');
  await expect(rows.nth(1)).toContainText('and 7 more threads');
  await expect(rows.nth(3)).toContainText('Pages outside a community');
  await expect(rows.nth(3)).toContainText('No single thread');
  await communities.scrollIntoViewIfNeeded();
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('communities.png'));
  await page.setViewportSize({ width: 375, height: 812 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('communities-phone-dark.png'));
});

test('the sources page shows the kinds behind each company, and where engines go on a domain', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/sources');
  const channels = page.getByRole('region', { name: 'Sources behind each company', exact: true });
  await expect(channels.getByRole('columnheader').nth(2)).toHaveText('Harbor Cafe');
  await expect(channels.getByRole('row').nth(1)).toContainText(/All sources\s*[\d,]+\s*64%/);
  await expect(channels.getByRole('row')).toHaveCount(6);
  const domains = page.getByRole('region', { name: 'Cited domains' });
  await domains.getByRole('button', { name: 'guides.example.com' }).click();
  const flow = domains.getByRole('region', { name: 'Where engines go on guides.example.com' });
  await expect(flow.getByRole('row').nth(1)).toContainText('/portland');
  await expect(flow.getByRole('row').nth(1)).toContainText('and 3 more pages');
  await expect(flow.getByRole('row').nth(2)).toContainText('Front page and pages below it');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('channels.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('channels-dark.png'));
});

test('the sources page counts by kind of site, and a kind a person names holds at once', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/sources');
  const kinds = page.getByRole('region', { name: 'Kinds of sources' });
  await expect(kinds.getByRole('row')).toHaveCount(5);
  await expect(kinds.getByRole('row').nth(1)).toContainText('Other');
  const domains = page.getByRole('region', { name: 'Cited domains' });
  await domains.getByRole('button', { name: 'guides.example.com' }).click();
  await domains.getByLabel('Kind of guides.example.com').fill('Partner sites');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('source-kinds.png'));
  await domains.getByRole('button', { name: 'Save kind' }).click();
  await expect(kinds.getByRole('row')).toHaveCount(6);
  await expect(kinds.getByRole('row').nth(1)).toContainText('Partner sites');
  await domains.getByRole('combobox', { name: 'Show', exact: true }).selectOption('Partner sites');
  await expect(domains.getByRole('button', { name: /\.example\.com$/ })).toHaveCount(1);
  await expect(domains.getByLabel('Company that guides.example.com belongs to')).toBeVisible();
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('source-kinds-dark.png'));
});

test('the searches page shows what engines searched for, and an engine that hides it reads as hiding it', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/searches');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Searches behind the answers');
  const engines = page.getByRole('region', { name: 'Which engines show what they search for' });
  await expect(engines.getByText('Shown in 100% of 990 answers')).toBeVisible();
  await expect(engines.getByText('Searches, and does not show for what')).toBeVisible();
  const phrases = page.getByRole('region', { name: 'What they searched for' });
  await expect(phrases.getByRole('row')).toHaveCount(5);
  await expect(phrases.getByRole('row').nth(1)).toContainText(/best breakfast portland 2026\s*406\s*5\s*72%/);
  await expect(page.getByRole('region', { name: 'Words the engines add' })).toContainText('reviews');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('searches.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('searches-dark.png'));
  await page.getByRole('search', { name: 'Filter the figures' }).getByLabel('Engine').selectOption('Made-up app');
  await expect(page.getByText('No engine showed a search in this period.')).toBeVisible();
});

test('a phrase whose answers nobody read for the brand yet shows no share', async ({ page, openAs }) => {
  await page.route(/\/api\/.*\/visibility\/searches/, async (route) => {
    const response = await route.fetch();
    const found = await response.json();
    const [first, ...others] = found.phrases;
    await route.fulfill({ response, json: { ...found, phrases: [{ ...first, read: 0, namingBrand: 0, brandRate: null }, ...others] } });
  });
  await openAs('visibility', '/projects/harbor-cafe/visibility/searches');
  const phrases = page.getByRole('region', { name: 'What they searched for' });
  await expect(phrases.getByRole('row').nth(1)).toContainText(/best breakfast portland 2026\s*406\s*5\s*—/);
  await expect(phrases.getByRole('row').nth(2)).toContainText(/\d%/);
  await expect(phrases.getByText('A phrase without a share waits for its answers to be read for your brand.')).toBeVisible();
});

test('the searches page shows product cards and ads apart from the cited pages, with their company and prompts', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/searches');
  const products = page.getByRole('region', { name: 'Products in the answers' });
  await expect(products.getByRole('row')).toHaveCount(3);
  await expect(products.getByRole('row').nth(1)).toContainText('Harbor Cafe breakfast box for six');
  await expect(products.getByRole('row').nth(1)).toContainText('54 US dollars');
  await expect(products.getByRole('row').nth(1)).toContainText(/, and 2 more$/);
  const ads = page.getByRole('region', { name: 'Ads in the answers' });
  await expect(ads.getByRole('row').nth(1)).toContainText('Nobody tracked');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('extras.png'));
  await page.getByRole('search', { name: 'Filter the figures' }).getByLabel('Engine').selectOption('Made-up model');
  await expect(ads.getByText('No answer of this period came with a sponsored block.')).toBeVisible();
});

test('the tone page of a project without a brand leads to the brand, and names alone give no tone', async ({ page, openAs }) => {
  await openAs('visibility', '/projects/green-bikes/visibility/tone');
  await expect(page.getByRole('heading', { name: 'No brand yet' })).toBeVisible();
  await page.getByRole('link', { name: 'Set the brand' }).click();
  const brand = page.getByRole('region', { name: 'Your brand', exact: true });
  await brand.getByLabel('Name', { exact: true }).fill('Green Bikes');
  await brand.getByLabel('Website').fill('green-bikes.example.com');
  await brand.getByRole('button', { name: 'Start with this brand' }).click();
  await expect(brand.getByRole('button', { name: 'Save the brand' })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'The tone is not read' })).toBeVisible();
  await expect(page.getByText('Verdicts come from names alone, because no model is chosen on the brand page yet.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Choose how answers are read' })).toHaveAttribute('href', '/projects/green-bikes/visibility/brand');
  await noSeriousFinding(page);
});

test('the tone page shows the score with its split, the weakest prompts, and passages that open their answers', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/tone');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Tone of the answers');
  await expect(page.getByRole('group', { name: 'Tone' })).toContainText('74');
  const engines = page.getByRole('region', { name: 'Tone on each engine' });
  await expect(engines.locator('tbody tr')).toHaveCount(2);
  const weakest = page.getByRole('region', { name: 'Least positive prompts' });
  await expect(weakest.getByRole('listitem')).toHaveCount(10);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('tone.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('tone-dark.png'));
  const again = page.getByRole('region', { name: 'Said again and again' });
  await expect(again).toContainText(/Negative · \d+ answers on /);
  await expect(again).not.toContainText('in one answer only');
  await expect(again.getByRole('link', { name: 'Harbor Cafe is often described as slow at weekends' })).toHaveAttribute('href', /\/visibility\/answers\/7e553000/);
  const words = page.getByRole('region', { name: 'In their words' });
  const quote = words.getByRole('listitem').filter({ hasText: 'often described as slow at weekends' }).first();
  await quote.getByRole('link').click();
  await expect(page).toHaveURL(/\/visibility\/answers\/7e553000/);
  await expect(page.locator('mark')).toHaveText('Harbor Cafe is often described as slow at weekends');
});

test('the answers behind the figures are searched by exact words, filtered, sorted, and one is read whole', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', '/projects/harbor-cafe/visibility/answers');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Answers');
  const list = page.getByRole('region', { name: 'Answers', exact: true });
  await expect(list.getByRole('listitem')).toHaveCount(25);
  await expect(list.getByRole('listitem').first()).toContainText('Named, place 1, recommended, positive');
  await expect(list.locator('mark').first()).toHaveText('Harbor Cafe is the one locals recommend');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('answers.png'));
  await list.getByRole('button', { name: 'Show more answers' }).click();
  await expect(list.getByRole('listitem')).toHaveCount(50);

  const search = page.getByRole('search', { name: 'Search the answers' });
  await search.getByLabel('Your brand').selectOption('Not read yet');
  await expect(list.getByRole('listitem')).toHaveCount(1);
  await expect(list.getByRole('listitem')).toContainText('Not read yet');
  await search.getByLabel('Your brand').selectOption('Named or not');
  await search.getByLabel('Exact words').fill('SLOW AT weekends');
  await search.getByRole('button', { name: 'Search' }).click();
  await expect(list.locator('mark').first()).toHaveText('slow at weekends');
  for (const marked of await list.locator('mark').allTextContents()) expect(marked).toBe('slow at weekends');
  await expect(page).toHaveURL(/text=SLOW/);
  await search.getByLabel('Tone').selectOption('Positive');
  await expect(list.getByText('No answers match')).toBeVisible();
  await search.getByLabel('Exact words').fill('');
  await search.getByRole('button', { name: 'Search' }).click();
  await search.getByLabel('Tone').selectOption('Every tone');
  await search.getByLabel('Order').selectOption('Least positive first');
  await expect(list.getByRole('listitem').first()).toContainText('negative');

  await list.getByRole('listitem').first().getByRole('link').click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Answer');
  const answer = page.getByRole('region', { name: /./ }).first();
  await expect(answer.locator('mark')).toHaveText('Harbor Cafe is often described as slow at weekends');
  const rulings = page.getByRole('table', { name: 'What it says of each company' });
  await expect(rulings.locator('tbody tr').first()).toContainText(/Harbor Cafe\s*Named\s*3\s*Negative/);
  await expect(page.getByRole('link', { name: 'Breakfast in Portland, place by place' })).toHaveAttribute('href', 'https://guides.example.com/portland-breakfast');
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('answer.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('answer-dark.png'));
  await page.getByRole('link', { name: 'All answers' }).click();
  await expect(list.getByRole('listitem')).toHaveCount(25);
});

test('the settings page shows the judge of the answers and each figure of its accuracy against its target', async ({ page, openAs, problems }, testInfo) => {
  await openAs('visibility', settings);
  await expect(openTab(page)).toHaveText(['Settings']);
  const judge = page.getByRole('region', { name: 'Judge', exact: true });
  await expect(judge.getByText('Verdicts come from names alone, because no model is chosen on the brand page yet. Tone and recommendations are not read.')).toBeVisible();
  await expect(judge.getByText('Version names-1, measured on Dec 22, 2026 on the 100 held-out answers of the labelled set set-1, with 238 labels.')).toBeVisible();
  await expect(judge.getByText('6 figures miss their target.')).toBeVisible();
  const figures = judge.getByRole('table', { name: 'Figures of the judge against their targets' });
  await expect(figures.getByRole('columnheader')).toHaveText(['Figure', 'Share', 'Target', 'Counted', 'Status']);
  const rows = figures.locator('tbody tr');
  await expect(rows).toHaveCount(8);
  await expect(rows.nth(0)).toContainText(/Right state\s*87\.8%\s*At least 97%\s*209 of 238\s*Misses/);
  await expect(rows.nth(1)).toContainText(/Real mentions found\s*100%\s*At least 98%\s*159 of 159\s*Meets/);
  await expect(rows.nth(2)).toContainText(/False mentions\s*36\.7%\s*At most 2%\s*29 of 79\s*Misses/);
  const missed = await rows.nth(0).getByText('Misses').evaluate((found) => getComputedStyle(found).color);
  const met = await rows.nth(1).getByText('Meets').evaluate((found) => getComputedStyle(found).color);
  expect(missed).not.toBe(met);
  const labels = judge.getByRole('table', { name: 'Right states by label' });
  await expect(labels.locator('tbody tr').filter({ hasText: 'Knows nothing' })).toContainText(/0%\s*0 of 14/);
  const languages = judge.getByRole('table', { name: 'Right states by language' });
  await expect(languages.locator('tbody tr')).toHaveCount(9);
  await expect(languages.locator('tbody tr').filter({ hasText: 'German' })).toContainText(/\d+ of \d+/);
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('settings-judge.png'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await noSeriousFinding(page);
  await capture(page, problems, testInfo.outputPath('settings-judge-dark.png'));
});

test('on a phone the engines, the imports, the samples and the figures of the judge are cards that fit the page', async ({ page, openAs }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  const pageWidth = () => page.evaluate(() => document.documentElement.scrollWidth);
  for (const [address, name] of [
    ['engines', 'Answer engines of the project'],
    ['engines', 'Sources this project imports from'],
    ['cost', 'Cost of each prompt on each engine'],
    ['settings', 'Figures of the judge against their targets'],
  ] as const) {
    await openAs('visibility', `/projects/harbor-cafe/visibility/${address}`);
    const table = page.getByRole('table', { name, exact: true });
    await expect(table.locator('tbody tr').first(), address).toBeVisible();
    const right = await table.locator('tbody td').evaluateAll((cells) => Math.max(...cells.map((cell) => cell.getBoundingClientRect().right)));
    expect(right, address).toBeLessThan(375);
    expect(await pageWidth(), address).toBe(375);
  }
});

const section = '/projects/harbor-cafe/visibility';
const rare = [
  ['Engines', `${section}/engines`],
  ['Cost', `${section}/cost`],
  ['Settings', `${section}/settings`],
] as const;

const always = ['Overview', 'Prompts', 'Share', 'Tone', 'Answers', 'Cited pages'];

test('one row leads to the pages of the section and, under "More", to those people need less often', async ({ page, openAs }) => {
  await openAs('visibility', section);
  await expect(openTab(page)).toHaveText(['Overview']);
  await expect(rowOf(page).getByRole('link', { name: 'Overview' })).toHaveAttribute('href', section);
  await rowOf(page).getByRole('link', { name: 'Prompts' }).click();
  await expect(page).toHaveURL(prompts);
  await expect(openTab(page)).toHaveText(['Prompts']);
  for (const [name, address] of rare) {
    await openRare(page, name);
    await expect(page).toHaveURL(address);
    await expect(rowOf(page).getByRole('link')).toHaveText([...always, name]);
  }
  await rowOf(page).getByRole('button', { name: 'More' }).click();
  await expect(page.getByRole('menuitem')).toHaveText(['Engines', 'Cost', 'Answer comparisons']);
});

/** The pages below a tab, each with the tab it stands for and the words of the link that leads to it. */
const below = [
  ['sources', 'Cited pages', 'See what the engines searched for', 'Searches behind the answers', `${section}/searches`],
  ['settings', 'Settings', 'See the names, sites, competitors and personas the answers are read for', 'Brand and competitors', `${section}/brand`],
] as const;

test('a page below a tab is reached by a link on it, and its tab stays open', async ({ page, openAs }) => {
  for (const [start, tab, link, title, address] of below) {
    await openAs('visibility', `${section}/${start}`);
    await page.getByRole('link', { name: link }).click();
    await expect(page).toHaveURL(address);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(title);
    await expect(openTab(page)).toHaveText([tab]);
  }
});
