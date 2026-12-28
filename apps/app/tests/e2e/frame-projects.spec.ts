// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import { expect, harborCafe, test } from './either-app.ts';
import { expectOpenPage, menuEntry, openFootMenu } from './menu.ts';

const picker = (page: Page) => page.getByLabel('Project', { exact: true });
const heading = (page: Page) => page.getByRole('heading', { level: 1 });

/** A promise and the function that ends the wait for it. */
function gate() {
  let open = () => {};
  const passed = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { passed, open };
}

async function fillIn(page: Page, name: string, domain: string) {
  await page.getByLabel('Project name').fill(name);
  await page.getByLabel('Site domain').fill(domain);
  await page.getByRole('button', { name: 'Create project' }).click();
}

test('the picker names every project and opens the overview of the chosen one', async ({ page, open }) => {
  await open('/projects/harbor-cafe/alerts');
  await expect(picker(page)).toHaveValue('harbor-cafe');
  await expect(picker(page).locator('option')).toHaveText(['Select project', 'Harbor Cafe', 'Green Bikes']);
  await expect(picker(page).locator('option').first()).toBeDisabled();
  await picker(page).selectOption('Green Bikes');
  await expect(page).toHaveURL('/projects/green-bikes/overview');
  await expect(page.locator('main header')).toContainText('green-bikes.example.com');
});

test('the picker has the projects after the first hundred', async ({ page, open, workspace }) => {
  workspace.projects = Array.from({ length: 130 }, (_, nr) => ({ ...harborCafe, id: `site-${nr}`, name: `Site ${nr}` }));
  await open('/projects/site-129/overview');
  await expect(picker(page)).toHaveValue('site-129');
  await expect(picker(page).locator('option')).toHaveCount(131);
});

test('the start and the providers page stand around the first project', async ({ page, open }) => {
  await open();
  await expect(picker(page)).toHaveValue('harbor-cafe');
  await expect(heading(page)).toHaveText('Overview');
  const research = page.locator('header.page-heading').getByRole('link', { name: 'New research' });
  await expect(research).toHaveAttribute('href', '/projects/harbor-cafe/research');
  await open('/providers');
  await expect(heading(page)).toHaveText('Providers');
  await expect(menuEntry(page, 'alerts')).toHaveAttribute('href', '/projects/harbor-cafe/alerts');
  await expectOpenPage(page, 'providers');
});

test('an empty workspace begins with the form, after the list was read', async ({ page, open, workspace }) => {
  const list = gate();
  workspace.projects = [];
  workspace.listWaits = list.passed;
  await open();
  await expect(page.getByText('Loading projects…')).toBeVisible();
  await expect(page.getByLabel('Project name')).toHaveCount(0);
  list.open();
  await expect(heading(page)).toHaveText('Create project');
  await expect(page.getByRole('heading', { level: 2, name: 'Project details' })).toBeVisible();
  await expect(page.getByLabel('Market')).toHaveValue('US');
  await expect(page.getByLabel('Language')).toHaveValue('en');
  await expect(page.getByRole('navigation', { name: 'Project navigation' })).toHaveCount(0);
  const menu = await openFootMenu(page);
  await expect(menu.getByRole('link', { name: 'Workspace providers' })).toHaveAttribute('href', '/providers');
});

test('a new project opens and is chosen in the picker', async ({ page, open }) => {
  await open('/projects/harbor-cafe/overview');
  await page.getByRole('link', { name: 'New project' }).click();
  await expect(page).toHaveURL('/projects/new');
  await expect(page.getByLabel('Project name')).toHaveAttribute('maxlength', '120');
  await fillIn(page, 'Corner Bakery', 'corner-bakery.example.com');
  await expect(page).toHaveURL('/projects/corner-bakery-example-com/overview');
  await expect(picker(page)).toHaveValue('corner-bakery-example-com');
  await expect(picker(page).locator('option')).toHaveText(['Select project', 'Corner Bakery', 'Harbor Cafe', 'Green Bikes']);
});

test('the form shows below any section of the id "new"', async ({ page, open }) => {
  await open('/projects/new/content');
  await expect(heading(page)).toHaveText('Create project');
  await expect(page.getByLabel('Project name')).toBeVisible();
  await expect(picker(page)).toHaveValue('');
});

test('a project that does not exist says so and leads back', async ({ page, open }) => {
  await open('/projects/gone/overview');
  await expect(page.getByRole('heading', { name: 'Project unavailable' })).toBeVisible();
  await expect(picker(page)).toHaveValue('');
  await page.getByRole('link', { name: 'Return to workspace' }).click();
  await expect(page).toHaveURL('/');
  await expect(picker(page)).toHaveValue('harbor-cafe');
});

test('a list that failed shows its error and nothing else', async ({ page, open, workspace }) => {
  workspace.listAnswer = { status: 503, body: { message: 'The list rests for a moment.' } };
  await open('/projects/gone/overview');
  await expect(page.getByRole('main').getByRole('alert')).toContainText('The list rests for a moment.');
  await expect(page.getByText('Project unavailable')).toHaveCount(0);
  await expect(page.getByText('Loading projects…')).toHaveCount(0);
});

test.describe('a request kept by the start page', () => {
  const request = 'Study corner-bakery.example.com for me';

  async function keep(page: Page, kept: { text: string; projectId?: string }) {
    await page.evaluate((value) => sessionStorage.setItem('pinler.start.request', JSON.stringify(value)), kept);
    await page.reload();
  }

  test('fills the form and goes along with the new project', async ({ page, open }) => {
    await open('/projects/new');
    await keep(page, { text: request });
    await expect(page.getByText(`Your request: ${request}`)).toBeVisible();
    await expect(page.getByText('Check the details, then create the project.')).toBeVisible();
    await expect(page.getByLabel('Site domain')).toHaveValue('corner-bakery.example.com');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page).toHaveURL('/projects/corner-bakery-example-com/si');
  });

  test('asks for the site when it names none', async ({ page, open }) => {
    await open('/projects/new');
    await keep(page, { text: 'Find new places to write about us' });
    await expect(page.getByText('Which site should Pinler study for it?')).toBeVisible();
    await expect(page.getByLabel('Site domain')).toHaveValue('');
  });

  test('stays out of the form when it has its project already', async ({ page, open }) => {
    await open('/projects/new');
    await keep(page, { text: request, projectId: 'harbor-cafe' });
    await expect(page.getByLabel('Project name')).toHaveValue('');
    await expect(page.getByText('Your request:')).toHaveCount(0);
  });
});
