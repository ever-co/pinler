// SPDX-License-Identifier: Apache-2.0
// The menu of a project, for every test that goes through it. It finds a page by its address and never by its name, and
// it holds for this app and for the old one it replaces, so a change of the menu or of a name changes this file. This
// app has one entry per area, and the pages of the area as tabs. The old one has one entry per page. The menus themselves
// are tested in `areas-navigation.spec.ts`, and in `frame-navigation.spec.ts` and `frame-narrow.spec.ts` for the old app.
import type { AreaId } from '@ever-pinler/contract-feature';
import { expect, type Locator, type Page } from '@playwright/test';

export const isOldApp = process.env.PINLER_OLD_APP_KEYS !== undefined;

export const projectMenu = (page: Page) => page.getByRole('navigation', { name: 'Project navigation' });

/** The button of the menu over the page, on a narrow screen. It names the open area. */
export const menuButton = (page: Page) => page.getByRole('button', { name: /^Menu: / });

/** The sidebar, beside the page or in the menu over it. */
const sidebar = (page: Page) => page.locator('.sidebar');

/** Opens the menu over the page where the sidebar has no room. True when it was closed before. */
export async function openMenu(page: Page): Promise<boolean> {
  if (isOldApp) return false;
  await expect(menuButton(page).or(sidebar(page))).toBeVisible();
  if (await sidebar(page).isVisible()) return false;
  await menuButton(page).click();
  await expect(sidebar(page)).toBeVisible();
  return true;
}

/** The button of the menu at the foot of the sidebar. The old app shows its links and buttons instead. */
export const footButton = (page: Page) => page.getByRole('button', { name: /^Account and workspace/ });

const footMenu = (page: Page) => page.getByRole('dialog', { name: /^Account and workspace/ });

/** Opens the menu at the foot, with the pages of the workspace, the source and signing out, and gives what holds them. */
export async function openFootMenu(page: Page): Promise<Locator> {
  if (isOldApp) return page.locator('body');
  const menu = footMenu(page);
  if (await menu.isVisible()) return menu;
  await openMenu(page);
  await footButton(page).click();
  await expect(menu).toBeVisible();
  return menu;
}

/** The choice of a workspace in the menu at the foot, which stays open. */
export const workspaceChoice = async (page: Page) => (await openFootMenu(page)).getByLabel('Workspace', { exact: true });

/** Reads which workspace is open, and closes the menus it opened. */
export async function expectWorkspace(page: Page, tenant: string, why?: string) {
  const wasClosed = await openMenu(page);
  await expect(await workspaceChoice(page), why).toHaveValue(tenant);
  if (isOldApp) return;
  await page.keyboard.press('Escape');
  await expect(footMenu(page)).toHaveCount(0);
  if (!wasClosed) return;
  await page.keyboard.press('Escape');
  await expect(sidebar(page)).toBeHidden();
}

const leave = (menu: Locator) => menu.getByRole('button', { name: 'Disconnect', exact: true });

/** Expects a person who signed in: the menu at the foot offers to sign out. It is closed again afterwards. */
export async function expectSignedIn(page: Page) {
  await expectWaysOut(page, 1);
}

/** Expects a visitor without an account, who has nothing to sign out of. */
export async function expectVisitor(page: Page) {
  await expectWaysOut(page, 0);
}

async function expectWaysOut(page: Page, buttons: number) {
  const menu = await openFootMenu(page);
  await expect(leave(menu)).toHaveCount(buttons);
  if (isOldApp) return;
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
}

/** Signs out through the menu at the foot. */
export async function disconnect(page: Page) {
  await leave(await openFootMenu(page)).click();
}

/** The pages the menu of the old app had, in its order with the new ones where they fit, each with its area. */
const areas = {
  overview: 'home',
  research: 'research',
  runs: 'research',
  'answer-cohorts': 'answers',
  mentions: 'mentions',
  visibility: 'answers',
  schedules: 'research',
  alerts: 'alerts',
  watchlist: 'research',
  'site-data': 'visits',
  'audit-history': 'health',
  actions: 'home',
  briefs: 'research',
  reports: 'reports',
  content: 'content',
  submissions: 'submissions',
  press: 'press',
  'saved-views': 'research',
  toolbox: 'toolbox',
  providers: 'connections',
} as const satisfies Record<string, AreaId>;
export type ProjectPage = keyof typeof areas;
export const projectPages = Object.keys(areas) as ProjectPage[];

/** The pages that stand in the same area. The entry of the area opens the first that is there. */
function besides(section: ProjectPage): readonly ProjectPage[] {
  if (isOldApp) return [section];
  return projectPages.filter((other) => areas[other] === areas[section]);
}

/** The addresses an entry can have, as one selector. */
const addressesOf = (section: ProjectPage) =>
  besides(section)
    .map((other) => `a[href$="/${other}"]`)
    .join(', ');

/** The link of the menu that leads to a page of the project, or to its area. */
export const menuEntry = (page: Page, section: ProjectPage) => projectMenu(page).locator(addressesOf(section));

/** The tab of a page, or its place in the menu at the end of the row. */
const tabs = (page: Page) => page.getByRole('navigation', { name: /, pages$/ });

/** On a phone the old app has one select in place of the links. */
const select = (page: Page) => projectMenu(page).getByRole('combobox');

async function isOldPhone(page: Page) {
  if (!isOldApp) return false;
  await expect(projectMenu(page)).toBeVisible();
  return select(page).isVisible();
}

/** The project of this name is the open one. */
export const expectProject = (page: Page, name: string) =>
  expect(page.getByLabel('Project', { exact: true }).locator('option:checked')).toHaveText(name);

/** Opens the group of an entry when it is folded. */
export async function unfold(page: Page, section: ProjectPage) {
  const entry = menuEntry(page, section);
  await expect(entry).toBeAttached();
  if (await entry.isVisible()) return;
  const lists = projectMenu(page).getByRole('list', { includeHidden: true });
  const list = await lists.filter({ has: page.locator(addressesOf(section)) }).getAttribute('id');
  await projectMenu(page).locator(`button[aria-controls="${list}"]`).click();
}

/** Opens a page of the open project the way a person does. */
export async function openPage(page: Page, section: ProjectPage) {
  const isOpen = new RegExp(`/projects/[^/]+/${section}$`);
  if (await isOldPhone(page)) await select(page).selectOption(section);
  else {
    await openMenu(page);
    await unfold(page, section);
    await menuEntry(page, section).click();
  }
  await expect(page).toHaveURL(new RegExp(`/projects/[^/]+/(${besides(section).join('|')})$`));
  if (isOpen.test(page.url())) return;
  const tab = tabs(page).locator(`a[href$="/${section}"]`);
  await expect(tabs(page)).toBeVisible();
  if ((await tab.count()) > 0) await tab.click();
  else {
    await tabs(page).getByRole('button').click();
    await page.getByRole('menu').locator(`a[href$="/${section}"]`).click();
  }
  await expect(page).toHaveURL(isOpen);
}

/** The menu marks this page of the project, or its area, as the open one, and no other. */
export async function expectOpenPage(page: Page, section: ProjectPage) {
  if (await isOldPhone(page)) return expect(select(page)).toHaveValue(section);
  const wasClosed = await openMenu(page);
  await expect(menuEntry(page, section)).toHaveAttribute('aria-current', 'page');
  await expect(projectMenu(page).locator('[aria-current="page"]')).toHaveCount(1);
  if (!wasClosed) return;
  await page.keyboard.press('Escape');
  await expect(sidebar(page)).toBeHidden();
}

/** The pages the menu leads to, in their order. */
export async function expectPages(page: Page, sections: readonly ProjectPage[]) {
  const links = projectMenu(page).locator('a');
  await expect(links).toHaveCount(sections.length);
  for (const [place, section] of sections.entries()) {
    await expect(links.nth(place)).toHaveAttribute('href', new RegExp(`/projects/[^/]+/${section}$`));
  }
}
