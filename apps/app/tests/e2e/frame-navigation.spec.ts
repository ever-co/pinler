// SPDX-License-Identifier: Apache-2.0
import { expect, isOldApp, test } from './either-app.ts';

const sections = [
  ['overview', 'Overview'],
  ['research', 'New research'],
  ['runs', 'Run history'],
  ['answer-cohorts', 'Answer comparisons'],
  ['mentions', 'Mentions'],
  ['schedules', 'Schedules'],
  ['alerts', 'Alerts'],
  ['watchlist', 'Watchlist'],
  ['audit-history', 'Audit history'],
  ['actions', 'Action plan'],
  ['briefs', 'Briefs'],
  ['reports', 'Reports'],
  ['content', 'Content'],
  ['submissions', 'Submissions'],
  ['press', 'Press'],
  ['saved-views', 'Saved views'],
  ['providers', 'Providers'],
] as const;

/** The pages of Home and Research. The old app has the way to new research on every other page as well. */
const besideNewResearch: readonly string[] = ['overview', 'actions', 'runs', 'schedules', 'watchlist', 'briefs', 'saved-views'];

test('every section stands in its place and opens under its heading', async ({ page, open }) => {
  test.slow();
  await open('/projects/harbor-cafe');
  const navigation = page.getByRole('navigation', { name: 'Project navigation' });
  const heading = page.locator('main header');
  await expect(navigation.getByRole('link')).toHaveText(sections.map(([, label]) => label));
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Overview');
  for (const [id, label] of sections) {
    const link = navigation.getByRole('link', { name: label, exact: true });
    await link.click();
    await expect(page).toHaveURL(`/projects/harbor-cafe/${id}`);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(label);
    await expect(link).toHaveAttribute('aria-current', 'page');
    await expect(navigation.locator('[aria-current="page"]')).toHaveCount(1);
    await expect(heading).toContainText('harbor-cafe.example.com · US · en');
    const hasButton = id !== 'research' && (isOldApp || besideNewResearch.includes(id));
    await expect(heading.getByRole('link', { name: 'New research' })).toHaveCount(hasButton ? 1 : 0);
  }
});

test('a page without a link in the navigation has its heading too', async ({ page, open }) => {
  const heading = page.getByRole('heading', { level: 1 });
  await open('/projects/harbor-cafe/runs/run-7');
  await expect(heading).toHaveText('Run evidence');
  await expect(page.getByRole('link', { name: 'Run history', exact: true }).first()).toHaveAttribute('aria-current', 'page');
  await open('/projects/harbor-cafe/agency-reports');
  await expect(heading).toHaveText('Agency reports');
  await open('/projects/harbor-cafe/si');
  await expect(heading).toHaveText('Overview');
});

test('the line above the heading leads back to the workspace and the project', async ({ page, open }) => {
  await open('/projects/green-bikes/alerts');
  // The new app shows the line in the top bar, the old one at the top of the page.
  const crumb = page.locator('.crumb');
  await crumb.getByRole('link', { name: 'Green Bikes', exact: true }).click();
  await expect(page).toHaveURL('/projects/green-bikes/overview');
  await crumb.getByRole('link', { name: 'Open your workspace' }).click();
  await expect(page).toHaveURL('/');
  await expect(crumb.getByRole('link', { name: 'Harbor Cafe', exact: true })).toBeVisible();
});
