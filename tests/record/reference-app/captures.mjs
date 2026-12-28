// SPDX-License-Identifier: Apache-2.0
// Takes pictures of every page of the reference app: as it opens, with every panel of it open, and one of each entry of a
// list that shows a single entry at a time.
// The browser and the image library come from the installed old code, so this repository needs neither.
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { sessionCookieOf } from './people.mjs';
import { addresses } from './settings.mjs';

const widths = { 1440: 900, 375: 812 };
const themes = ['light', 'dark'];
const pieceHeight = 8000;
const maxBytes = 300_000;
const qualities = [82, 74, 66, 58, 50, 40];
const settleLimitMs = 15_000;
// Some pages ask again every few seconds, so a quiet network never comes.
const quietLimitMs = 3000;

function libraries(oldCode) {
  const fromWeb = createRequire(join(oldCode, 'apps/web/package.json'));
  const { chromium } = createRequire(fromWeb.resolve('@playwright/test'))('playwright');
  const sharp = createRequire(fromWeb.resolve('next'))('sharp');
  return { chromium, sharp };
}

// Installing a newer Playwright anywhere on a computer can remove the browser of this one, so the installed Chrome stands in.
function launch(chromium) {
  const named = process.env.PINLER_TEST_BROWSER;
  if (named) return chromium.launch({ executablePath: named });
  if (existsSync(chromium.executablePath())) return chromium.launch();
  return chromium.launch({ channel: 'chrome' });
}

// Pictures and links to other sites are answered by the stand-in, as they are for the server.
async function answerFromStandIn(route) {
  const request = route.request();
  const headers = { ...request.headers(), 'x-standin-url': request.url() };
  const response = await fetch(addresses.standIn + '/outside', { headers });
  const body = Buffer.from(await response.arrayBuffer());
  await route.fulfill({ status: response.status, contentType: response.headers.get('content-type') ?? undefined, body });
}

async function settle(page) {
  const busy = () => {
    const waiting = [...document.querySelectorAll('[aria-busy="true"]')].some((element) => element.checkVisibility());
    const loading = /(^|\n)\s*(Loading|Reading|Checking)\b[^\n]*(…|\.\.\.)/.test(document.body.innerText);
    return waiting || loading;
  };
  await page.waitForLoadState('networkidle', { timeout: quietLimitMs }).catch(() => undefined);
  await page.waitForFunction('!(' + busy + ')()', undefined, { timeout: settleLimitMs }).catch(() => undefined);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(250);
}

const openedMark = 'data-capture-opened';
const closedPanels = 'details:not([open]) > summary, [aria-expanded="false"]';

// Opens every closed panel once. Opening one can bring another, so it looks again until nothing new is closed.
// Opening a panel may close its neighbour, as in a list that shows one entry at a time: each is still clicked only once.
async function openPanels(page, within = page.locator('main')) {
  const unmarked = closedPanels.split(', ').map((selector) => selector + ':not([' + openedMark + '])').join(', ');
  let opened = 0;
  for (let left = 150; left > 0; left -= 1) {
    // The element itself, because a locator would look again and find the next one once this one is marked.
    const closed = within.locator(unmarked).filter({ visible: true });
    if (!(await closed.count())) break;
    const panel = await closed.first().elementHandle();
    await panel.evaluate((element, name) => element.setAttribute(name, ''), openedMark);
    if (!(await panel.isEnabled())) continue;
    await press(panel);
    opened += 1;
  }
  if (opened) await settle(page);
  return opened;
}

// A list that loads above a button keeps moving it, and a click that waits for it to stand still gives up.
async function press(panel) {
  await panel.click({ timeout: 3000 }).catch(() => panel.evaluate((element) => element.click()));
}

function cameraFor(sharp, folder, index) {
  async function store(png, file) {
    for (const quality of qualities) {
      const image = await sharp(png).webp({ quality }).toBuffer();
      const last = quality === qualities.at(-1);
      if (image.length > maxBytes && !last) continue;
      if (image.length > maxBytes) throw new Error(file + ' stays over ' + maxBytes + ' bytes.');
      await writeFile(join(folder, file), image);
      return;
    }
  }
  async function takePage(page, { section, state, width, theme, path, closedPanels: left = null }) {
    const height = await page.evaluate(() => document.documentElement.scrollHeight);
    const files = [];
    for (let top = 0, piece = 1; top < height; top += pieceHeight, piece += 1) {
      const rest = height - top;
      const clip = { x: 0, y: top, width: Number(width), height: Math.min(pieceHeight, rest) };
      const suffix = piece === 1 ? '' : '-part' + piece;
      const file = [section, state, width, theme].join('-') + suffix + '.webp';
      await store(await page.screenshot({ fullPage: true, clip, animations: 'disabled', caret: 'hide' }), file);
      files.push(file);
    }
    index.push({ section, state, width: Number(width), theme, path, files, closedPanels: left });
  }

  async function takeCard(card, { section, state, width, theme, path }) {
    const file = [section, state, width, theme].join('-') + '.webp';
    await store(await card.screenshot({ animations: 'disabled', caret: 'hide' }), file);
    index.push({ section, state, width: Number(width), theme, path, files: [file] });
  }

  return { takePage, takeCard };
}

async function signIn(page, key) {
  await page.goto(addresses.web + '/');
  await page.getByRole('button', { name: 'Use a workspace access key' }).click();
  await page.getByLabel('Workspace access key').fill(key);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByLabel('Workspace access key').waitFor({ state: 'detached' });
}

// In a list that shows one entry at a time, opening every panel leaves all entries but the last closed again.
async function takeEntries(page, shot, camera) {
  const reopened = page.locator('main').locator(closedPanels).and(page.locator('button[' + openedMark + ']')).filter({ visible: true });
  const entries = await reopened.elementHandles();
  for (const [position, entry] of entries.entries()) {
    // Closing an entry takes the buttons inside it away. They come back, new, when their entry opens again.
    const isClosed = await entry.evaluate((element) => element.isConnected && element.getAttribute('aria-expanded') === 'false');
    if (!isClosed) continue;
    await press(entry);
    await settle(page);
    const isSame = await entry.evaluate((element) => element.isConnected);
    if (!isSame) continue;
    const card = (await entry.evaluateHandle((element) => element.closest('li, article') ?? element.closest('section'))).asElement();
    await card.evaluate((element) => element.setAttribute('data-capture-card', ''));
    const inCard = page.locator('[data-capture-card]');
    await openPanels(page, inCard);
    await camera.takeCard(card, { ...shot, state: shot.state + '-entry' + (position + 1) });
    await card.evaluate((element) => element.removeAttribute('data-capture-card'));
  }
}

const signInForm = { role: 'heading', name: 'Sign in to your workspace' };

async function visit(page, { section, state, path, open = true, before, act, asksToSignIn }, look, camera) {
  const shot = { section, state, path, ...look };
  // The same page with another fragment would only scroll.
  await page.goto('about:blank');
  await page.unrouteAll({ behavior: 'ignoreErrors' });
  if (before) await before(page);
  await page.goto(addresses.web + path);
  await settle(page);
  const asks = await page.getByRole(signInForm.role, { name: signInForm.name }).count();
  if (asks && !asksToSignIn) throw new Error('the page asks to sign in');
  if (act) {
    await act(page);
    await settle(page);
  }
  await camera.takePage(page, shot);
  if (!open || !(await openPanels(page))) return;
  const left = await page.locator('main').locator(closedPanels).filter({ visible: true }).count();
  await camera.takePage(page, { ...shot, state: state + '-open', closedPanels: left });
  // The dark theme only changes colours, which the other pictures show already.
  if (look.theme === 'light') await takeEntries(page, shot, camera);
}

async function visitAll(browser, { key, cookies, pages }, look, camera, problems) {
  const { width, theme } = look;
  const context = await browser.newContext({ viewport: { width: Number(width), height: widths[width] }, colorScheme: theme,
    locale: 'en-GB', timezoneId: 'Europe/Paris', reducedMotion: 'reduce' });
  const isOutside = (url) => url.protocol.startsWith('http') && url.hostname !== '127.0.0.1';
  await context.route(isOutside, answerFromStandIn);
  if (cookies) await context.addCookies(cookies);
  const page = await context.newPage();
  if (key) await signIn(page, key);
  for (const wanted of pages) {
    try {
      await visit(page, { asksToSignIn: !key && !cookies, ...wanted }, look, camera);
    } catch (error) {
      problems.push([wanted.section, wanted.state, width, theme].join('-') + ': ' + error.message.split('\n')[0]);
    }
  }
  await context.close();
}

async function cookiesOf(dataFolder, { who, workspace }) {
  if (!who) return undefined;
  const session = await sessionCookieOf(dataFolder, who);
  if (!workspace) return [session];
  return [session, { name: 'pinler_workspace', value: workspace, url: addresses.web }];
}

// Every page is taken at both widths and in both themes, only the single entries of a list are not taken in the dark.
function missingLooks(index) {
  const pages = Map.groupBy(index.filter(({ state }) => !/-entry\d+$/.test(state)), ({ section, state }) => section + '-' + state);
  const wanted = Object.keys(widths).length * themes.length;
  const incomplete = [...pages].filter(([, shots]) => shots.length !== wanted);
  return incomplete.map(([page, shots]) => page + ': taken in ' + shots.length + ' of ' + wanted + ' looks');
}

// `sets` names groups of pages that share one browser, signed in with a workspace `key`, as one of the people or not at
// all: [{ key, who, workspace, pages: [{ section, state, path, open, before, act, asksToSignIn }] }].
// The four looks of a group are taken side by side.
export async function takeCaptures({ oldCode, dataFolder, folder, sets, only }) {
  const { chromium, sharp } = libraries(oldCode);
  await mkdir(folder, { recursive: true });
  const index = [];
  const problems = [];
  const camera = cameraFor(sharp, folder, index);
  const looks = Object.keys(widths).flatMap((width) => themes.map((theme) => ({ width, theme })));
  const browser = await launch(chromium);
  console.info('Browser ' + browser.version());
  try {
    for (const set of sets) {
      const wanted = set.pages.filter(({ section }) => !only || only.includes(section));
      if (!wanted.length) continue;
      const cookies = await cookiesOf(dataFolder, set);
      await Promise.all(looks.map((look) => visitAll(browser, { key: set.key, cookies, pages: wanted }, look, camera, problems)));
      console.info(index.length + ' pictures so far');
    }
  } finally {
    await browser.close();
  }
  return { index, problems: [...problems, ...missingLooks(index)] };
}
