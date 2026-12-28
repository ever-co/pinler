// SPDX-License-Identifier: Apache-2.0
import { expect, isOldApp, test } from './either-app.ts';

const wrongAddresses = [
  '/nothing',
  '/projects',
  '/projects/harbor-cafe/nothing',
  '/projects/harbor-cafe/alerts/7',
  '/projects/harbor-cafe/runs/7/8',
  '/projects/harbor%20cafe',
  '/projects/harbor.cafe/alerts',
];

for (const address of wrongAddresses) {
  test(`${address} is no page, signed in or not`, async ({ page, open, openSignedOut }) => {
    const statuses: number[] = [];
    page.on('response', (response) => {
      if (response.request().isNavigationRequest()) statuses.push(response.status());
    });
    await openSignedOut(address);
    await open(address);
    expect(statuses).toEqual([404, 404]);
    await expect(page.getByRole('navigation', { name: 'Project navigation' })).toHaveCount(0);
  });
}

test('an answer the app cannot draw leaves a page that can be drawn again', async ({ page, open, workspace, problems }) => {
  workspace.listAnswer = { status: 200, body: [null] };
  await open('/projects/harbor-cafe/alerts');
  await expect(page.getByRole('heading', { name: 'Workspace unavailable' })).toBeVisible();
  await expect(page.getByText('Reload this view to try again.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Reload view' })).toBeVisible();
  // The app also names the error in the console, and nothing else.
  if (!isOldApp) expect(problems).toEqual([expect.stringContaining("property 'id'")]);
  problems.splice(0);
});
