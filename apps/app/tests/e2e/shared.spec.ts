// SPDX-License-Identifier: Apache-2.0
// Pages opened by a shared link, and pages for print, on the pages of the fixture.
import type { Request } from '@playwright/test';
import { expect, test } from './browser.ts';
import { expectSignInScreen, whileStandingIn } from './stand-ins.ts';

const isSharedCall = (request: Request) => request.url().includes('/api/fixture/shared/');

test('a shared page sends its token only as a header, without cookie and referrer', async ({ page, openAs, browserName }) => {
  const addresses: string[] = [];
  page.on('request', (request) => addresses.push(request.url()));
  const call = page.waitForRequest(isSharedCall);
  await openAs('nobody', '/fixture/shared/r1#share_abcd1234');
  await expect(page.getByTestId('shared')).toHaveText('Page r1, opened with 1234');
  const request = await call;
  expect(await request.headerValue('authorization')).toBe('Bearer share_abcd1234');
  const answer = await (await request.response())?.json();
  // The WebKit of the tests on Windows adds the cookies of the test to every request, whatever the page asks for.
  const cookieIsAdded = browserName === 'webkit' && process.platform === 'win32';
  expect(answer.received).toEqual({ cookie: cookieIsAdded, referrer: false });
  expect(addresses.filter((address) => address.includes('share_'))).toEqual([]);
});

test('a new part after # drops what was read, and a part without the shape reads nothing', async ({ page, openAs }) => {
  await openAs('nobody', '/fixture/shared/r1#share_abcd1234');
  const shared = page.getByTestId('shared');
  await expect(shared).toHaveText('Page r1, opened with 1234');
  const next = page.waitForRequest(isSharedCall);
  await page.evaluate(() => {
    window.location.hash = 'share_wxyz5678';
  });
  expect(await (await next).headerValue('authorization')).toBe('Bearer share_wxyz5678');
  await expect(shared).toHaveText('Page r1, opened with 5678');
  const calls: Request[] = [];
  page.on('request', (request) => {
    if (isSharedCall(request)) calls.push(request);
  });
  await page.evaluate(() => {
    window.location.hash = 'share';
  });
  await expect(page.getByRole('alert')).toHaveText('Open the complete link you were given.');
  await expect(shared).toHaveCount(0);
  expect(calls).toEqual([]);
});

test('a page for print without a session signs in and returns to the same address', async ({ page, openAs }) => {
  const address = '/fixture/print/7?copy=2#part-3';
  await openAs('nobody', address);
  await expectSignInScreen(page);
  await expect(page).toHaveURL(address);
  await whileStandingIn('fixture-sign-in', async () => {
    await page.getByRole('button', { name: 'Continue' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('A page on its own');
    await expect(page).toHaveURL(address);
  });
});
