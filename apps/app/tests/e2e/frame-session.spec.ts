// SPDX-License-Identifier: Apache-2.0
import { expect, test } from './either-app.ts';
import { footButton, openFootMenu } from './menu.ts';

test('the button of Ever SI says what it opens and whether it is open', async ({ page, open }) => {
  await open('/projects/harbor-cafe/alerts');
  const launcher = page.getByRole('button', { name: 'Ever SI', exact: true });
  await expect(launcher).toHaveAttribute('aria-expanded', 'false');
  const panelId = await launcher.getAttribute('aria-controls');
  const panel = page.locator(`[id="${panelId}"]`);
  await launcher.click();
  await expect(launcher).toHaveAttribute('aria-expanded', 'true');
  await expect(panel).toBeVisible();
  await launcher.click();
  await expect(launcher).toHaveAttribute('aria-expanded', 'false');
  await expect(panel).toBeHidden();
});

test('"Disconnect" ends the session, and the same address asks to sign in', async ({ page, open }) => {
  const address = '/projects/harbor-cafe/alerts';
  await open(address);
  await (await openFootMenu(page)).getByRole('button', { name: 'Disconnect' }).click();
  await expect(page).toHaveURL('/');
  const navigation = page.getByRole('navigation', { name: 'Project navigation' });
  await expect(page.getByRole('button', { name: 'Disconnect' })).toHaveCount(0);
  await expect(footButton(page)).toHaveCount(0);
  await expect(navigation).toHaveCount(0);
  await page.goto(address);
  await expect(page).toHaveURL(address);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await expect(navigation).toHaveCount(0);
});

test('a sign-out that fails says so and keeps the page', async ({ page, open, workspace }) => {
  workspace.signOutFails = 'Sign-out rests for a moment.';
  await open('/projects/harbor-cafe/alerts');
  await (await openFootMenu(page)).getByRole('button', { name: 'Disconnect' }).click();
  await expect(page.getByRole('main').getByRole('alert').first()).toContainText('Sign-out rests for a moment.');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alerts');
});
