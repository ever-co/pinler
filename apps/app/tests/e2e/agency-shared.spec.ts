// SPDX-License-Identifier: Apache-2.0
// The page a reader opens by the link of an agency report: without an account, with the token in no address, and with
// nothing left on the screen once the link or a source ended.
import { readFile } from 'node:fs/promises';
import type { Page, Route } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const phone = { width: 375, height: 812 };
const pictures = process.env.PINLER_RESEARCH_SCREENSHOTS;
const harbor = '/api/v1/projects/harbor-cafe/agency-reports';

/** Calls the API as the open page does. */
const call = (page: Page, method: string, address: string, body?: unknown) =>
  page.evaluate(
    async ([verb, path, sent]) => {
      const headers = { 'content-type': 'application/json' };
      const init = sent === undefined ? { method: verb } : { method: verb, headers, body: JSON.stringify(sent) };
      return (await fetch(path, init)).json();
    },
    [method, address, body] as const,
  );

/** The agency makes a link to its report, for all of its sources. */
async function link(page: Page) {
  const [report] = await call(page, 'GET', harbor);
  const sources: { approvalId: string }[] = await call(page, 'GET', `${harbor}/${report.id}/sources`);
  const approvalIds = sources.map(({ approvalId }) => approvalId);
  const { token } = await call(page, 'POST', `${harbor}/${report.id}/share`, { approvalIds });
  return { report: report.id as string, token: token as string, address: `/shared/agency/${report.id}#${token}` };
}

test('a shared link opens the counts and nothing else, and no address holds its token', async ({ page, openAs }, testInfo) => {
  await openAs('key', '/projects/harbor-cafe');
  const made = await link(page);
  const addresses: string[] = [];
  page.on('request', (request) => addresses.push(request.url()));
  await openAs('nobody', made.address);
  await expect(page.getByRole('heading', { level: 1, name: 'Quarterly visibility' })).toBeVisible();
  await expect(page).toHaveTitle(/Shared agency report/);
  await expect(page.getByText('3 approved sources')).toBeVisible();
  const list = page.getByRole('listitem');
  await expect(list.filter({ hasText: 'Project cited' })).toContainText('71');
  await expect(list.filter({ hasText: 'Competing citation, no project citation' })).toContainText('53');
  await page.getByText('South region', { exact: true }).click();
  await expect(page.getByRole('group').filter({ hasText: 'South region' }).getByRole('definition').first()).toHaveText('31');
  expect(addresses.filter((address) => address.includes('pshr_'))).toEqual([]);
  for (const [size, viewport] of [['desktop', null], ['phone', phone]] as const) {
    if (viewport) await page.setViewportSize(viewport);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0);
    for (const theme of ['light', 'dark'] as const) {
      await page.emulateMedia({ colorScheme: theme });
      await noSeriousFinding(page);
      if (pictures) await page.screenshot({ path: `${pictures}/${testInfo.project.name}-agency-shared-${size}-${theme}.png`, fullPage: true });
    }
  }
});

test('a file is read anew, and a link that ended leaves nothing on the screen', async ({ page, openAs, context }) => {
  await openAs('key', '/projects/harbor-cafe');
  const made = await link(page);
  const reader = await context.newPage();
  await reader.goto(made.address);
  const download = reader.getByRole('button', { name: 'Download approved counts' });
  const pending = reader.waitForEvent('download');
  await download.click();
  const file = await pending;
  expect(file.suggestedFilename()).toBe('agency-citation-coverage.json');
  const saved = JSON.parse(await readFile(await file.path(), 'utf8'));
  expect(saved.totalSources).toBe(3);
  expect(Object.keys(saved.sources[0]).sort()).toEqual(['coverage', 'label']);

  await call(page, 'DELETE', `${harbor}/${made.report}/share`);
  await download.click();
  await expect(reader.getByRole('alert')).toHaveText('The shared report is unavailable. Its owner can issue a fresh link.');
  await expect(download).toHaveCount(0);
  await expect(reader.getByText('North region')).toHaveCount(0);
  await expect(reader.getByRole('heading', { level: 1 })).toHaveText('Shared agency report');
});

test('a server that is busy or out of reach says so, and the link is asked again', async ({ page, openAs }) => {
  await openAs('key', '/projects/harbor-cafe');
  const made = await link(page);
  const busy = { status: 429, json: { status: 429, code: 'rate_limited', message: 'Too many requests. Try again in 40 seconds.' } };
  let answer: (route: Route) => Promise<void> = (route) => route.fulfill(busy);
  await page.route('**/api/v1/shared/agency-reports/**', (route) => answer(route));
  await openAs('nobody', made.address);
  const alert = page.getByRole('alert');
  const refresh = page.getByRole('button', { name: 'Refresh coverage' });
  await expect(alert).toHaveText('Too many requests. Try again in 40 seconds.');
  await expect(page.getByText('approved sources')).toHaveCount(0);

  answer = (route) => route.abort();
  await refresh.click();
  await expect(alert).toHaveText('Unable to reach the research API.');
  answer = (route) => route.continue();
  await refresh.click();
  await expect(page.getByText('3 approved sources')).toBeVisible();
  await expect(alert).toHaveCount(0);

  // A file that could not be saved leaves the counts, and its reason goes with the next read.
  answer = (route) => route.fulfill(busy);
  await page.getByRole('button', { name: 'Download approved counts' }).click();
  await expect(alert).toHaveText('Too many requests. Try again in 40 seconds.');
  await expect(page.getByText('3 approved sources')).toBeVisible();
  answer = (route) => route.continue();
  await refresh.click();
  await expect(alert).toHaveCount(0);
  await expect(page.getByText('3 approved sources')).toBeVisible();
});

test('six sources come in two pages, and one page is left when a client takes its counts back', async ({ page, openAs, context }) => {
  await openAs('key', '/projects/harbor-cafe');
  const [report] = await call(page, 'GET', harbor);
  const { token } = await call(page, 'POST', `${harbor}/${report.id}/invitation`);
  const approvals = '/api/v1/projects/green-bikes/agency-approvals';
  const given: string[] = [];
  for (const label of ['Bike shop', 'Repair shop', 'Winter store']) {
    const yes = { reportId: report.id, token, dataset: 'answer-citation-evidence', label };
    given.push((await call(page, 'POST', approvals, yes)).approvalId);
  }
  const made = await link(page);
  const reader = await context.newPage();
  await reader.goto(made.address);
  const pages = reader.getByRole('navigation', { name: 'Pages of sources' });
  await expect(reader.getByText('6 approved sources')).toBeVisible();
  await expect(pages).toContainText(/1–5 of 6/);
  await expect(reader.getByText('Winter store')).toHaveCount(0);
  await pages.getByRole('button', { name: 'Next sources' }).click();
  await expect(reader.getByText('Winter store')).toBeVisible();
  await expect(pages.getByRole('button', { name: 'Next sources' })).toBeDisabled();
  await pages.getByRole('button', { name: 'Previous sources' }).click();
  await expect(reader.getByText('Bike shop')).toBeVisible();

  await pages.getByRole('button', { name: 'Next sources' }).click();
  await expect(reader.getByText('Winter store')).toBeVisible();
  await call(page, 'DELETE', `${approvals}/${given[0]}`);
  await reader.getByRole('button', { name: 'Refresh coverage' }).click();
  await expect(reader.getByText('5 approved sources')).toBeVisible();
  await expect(reader.getByText('North region')).toBeVisible();
  await expect(pages).toHaveCount(0);
});

test('a part of a link says what to do, and reads nothing', async ({ page, openAs }) => {
  const calls: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('/shared/agency-reports/')) calls.push(request.url());
  });
  await openAs('nobody', '/shared/agency/a9e6c100-0000-4000-8000-000000000001#pshr_short');
  await expect(page.getByRole('alert')).toHaveText('Open the complete link supplied by the report owner.');
  expect(calls).toEqual([]);
});
