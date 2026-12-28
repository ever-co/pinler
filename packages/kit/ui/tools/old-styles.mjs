// SPDX-License-Identifier: Apache-2.0
// Puts the markup of each page of the kit under the old global stylesheet and under the new stylesheets, and lists
// every computed value that differs. Then appends the three stylesheets loaded on demand at the end of each page and
// lists every computed value that moves.
//
// Needs a test build of the app served at KIT_HOST and the old app served at OLD_APP:
//   node packages/kit/ui/tools/old-styles.mjs [report.json]
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const app = fileURLToPath(new URL('../../../../apps/app/package.json', import.meta.url));
const { chromium, webkit } = createRequire(app)('@playwright/test');
const kitFiles = ['base', 'frame', 'vocabulary', 'research', 'entry', 'assistant'];
const kit = process.env.KIT_HOST ?? 'http://127.0.0.1:24512';
const old = process.env.OLD_APP ?? 'http://127.0.0.1:24311';
const pages = ['/kit/base', '/kit/vocabulary', '/kit/research', '/kit/entry', '/kit/assistant', '/kit/frame', '/kit/error'];
// The buttons that put a page in its other states, pressed one at a time after a fresh load.
const states = { '/kit/assistant': ['Place on left', 'Expand panel', 'Close Ever SI'] };
const widths = [1440, 375];
const schemes = ['light', 'dark'];
const onDemand = ['research', 'entry', 'assistant'];

async function text(url) {
  const answer = await fetch(url);
  if (!answer.ok) {
    throw new Error(`${url}: ${answer.status}`);
  }
  return answer.text();
}

async function stylesheetsOf(host, page) {
  const html = await text(host + page);
  const links = [...html.matchAll(/href="([^"]+\.css)"/g)].map((match) => match[1]);
  return Promise.all(links.map((link) => text(new URL(link, host).href)));
}

/** The old global stylesheet is the one that names the frame; the others belong to single screens. */
async function oldGlobalStylesheet() {
  const sheets = await stylesheetsOf(old, '/');
  const global = sheets.find((sheet) => sheet.includes('.app-shell'));
  if (!global) {
    throw new Error('the old app served no stylesheet with the frame');
  }
  return global;
}

/** Each stylesheet loaded on demand is a file of its own in the build, found by its layer on the page that loads it. */
async function onDemandStylesheets(browser) {
  const page = await browser.newPage();
  const addresses = new Set();
  for (const layer of onDemand) {
    await page.goto(`${kit}/kit/${layer}`, { waitUntil: 'networkidle' });
    await page.locator('h1').first().waitFor({ state: 'attached' });
    const links = await page.evaluate(() => [...document.querySelectorAll('link[rel="stylesheet"]')].map((link) => link.href));
    for (const link of links) {
      addresses.add(link);
    }
  }
  await page.close();
  const sheets = await Promise.all([...addresses].map(text));
  const found = {};
  for (const layer of onDemand) {
    found[layer] = sheets.find((sheet) => new RegExp(`@layer ${layer}\\s*\\{`).test(sheet));
    if (!found[layer]) {
      throw new Error(`no stylesheet of the build holds the layer ${layer}`);
    }
  }
  return found;
}

function readStyles() {
  const skipped = new Set(['SCRIPT', 'STYLE', 'TEMPLATE', 'LINK']);
  const label = (element) => `${element.tagName.toLowerCase()}.${element.getAttribute('class') ?? ''}`.replace(/\.$/, '');
  return [...document.body.querySelectorAll('*')]
    .filter((element) => !skipped.has(element.tagName))
    .map((element) => {
      const name = `${label(element.parentElement)} > ${label(element)}`;
      const style = getComputedStyle(element);
      const values = {};
      // WebKit keeps old values for what is not drawn; the states that show it measure it.
      if (element.closest('[hidden]') !== null) {
        return { name, inPart: false, values };
      }
      for (const property of style) {
        if (!property.startsWith('--')) {
          values[property] = style.getPropertyValue(property);
        }
      }
      values['::placeholder color'] = getComputedStyle(element, '::placeholder').color;
      // A part with a stylesheet module of its own is compared with its part, not with the global stylesheet.
      let inPart = false;
      for (let node = element; node; node = node.parentElement) {
        if ([...node.classList].some((className) => /^_[A-Za-z]+_[a-z0-9]{5}_\d+$/.test(className))) {
          inPart = true;
        }
      }
      return { name, inPart, values };
    });
}

/** Layout rounds lengths to 1/64 of a pixel, so the last digits carry no meaning. */
function same(left, right) {
  if (left === right) {
    return true;
  }
  if (left === undefined || right === undefined) {
    return false;
  }
  const number = /-?\d+(\.\d+)?/g;
  if (left.replace(number, '#') !== right.replace(number, '#')) {
    return false;
  }
  const leftNumbers = left.match(number) ?? [];
  const rightNumbers = right.match(number) ?? [];
  return leftNumbers.every((value, index) => Math.abs(value - rightNumbers[index]) <= 0.05);
}

function differences(before, after, where, found, partsFound = found) {
  if (before.length !== after.length) {
    throw new Error(`${where}: ${before.length} elements against ${after.length}`);
  }
  before.forEach((element, index) => {
    for (const property of Object.keys(element.values)) {
      const left = element.values[property];
      const right = after[index].values[property];
      if (!same(left, right)) {
        const key = `${element.name} | ${property} | ${left.slice(0, 80)} | ${(right ?? '').slice(0, 80)}`;
        let target = found;
        if (element.inPart) {
          target = partsFound;
        }
        const entry = target.get(key) ?? { count: 0, where };
        entry.count += 1;
        target.set(key, entry);
      }
    }
  });
}

async function settle(page) {
  await page.locator('h1').first().waitFor({ state: 'attached' });
  await page.waitForFunction(() => [...document.images].every((image) => image.complete));
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => document.activeElement?.blur());
}

/** Each page as it loads, then once per button of its other states. */
function visits() {
  const list = [];
  for (const path of pages) {
    list.push([path]);
    for (const button of states[path] ?? []) {
      list.push([path, button]);
    }
  }
  return list;
}

function classesOn(elements, seen) {
  for (const element of elements) {
    const names = element.name.split(' > ')[1].split(/[.\s]+/).slice(1);
    for (const name of names) {
      seen.add(name);
    }
  }
}

const oldGlobal = await oldGlobalStylesheet();
const finder = await chromium.launch();
const lateSheets = await onDemandStylesheets(finder);
await finder.close();
const againstOld = new Map();
const lateMoves = new Map();
const partsAgainstOld = new Map();
const seen = new Set();
let compared = 0;
for (const engine of [chromium, webkit]) {
  const browser = await engine.launch();
  for (const scheme of schemes) {
    for (const width of widths) {
      const context = await browser.newContext({ colorScheme: scheme, viewport: { width, height: 900 }, reducedMotion: 'reduce' });
      const page = await context.newPage();
      for (const [path, button] of visits()) {
        const where = `${engine.name()} ${width} ${scheme} ${path} ${button ?? ''}`.trim();
        await page.goto(kit + path, { waitUntil: 'networkidle' });
        await settle(page);
        if (button) {
          const control = page.getByRole('button', { name: button, exact: true });
          if (!(await control.isVisible())) {
            continue;
          }
          // A click from a script: a pointer would leave a hover behind, and a hidden control may keep it.
          await control.evaluate((element) => element.click());
          await page.evaluate(() => document.activeElement?.blur());
        }
        const current = await page.evaluate(readStyles);
        classesOn(current, seen);
        compared += current.length;
        const markup = await page.evaluate(() => document.body.innerHTML);
        for (const [layer, sheet] of Object.entries(lateSheets)) {
          await page.evaluate((css) => {
            const style = document.createElement('style');
            style.textContent = css;
            document.body.append(style);
          }, sheet);
          differences(current, await page.evaluate(readStyles), `${where} + ${layer}.css`, lateMoves);
        }
        const oldPage = `<!doctype html><html lang="en"><head><style>${oldGlobal}</style></head><body>${markup}</body></html>`;
        await page.route(`${kit}/old-styles`, (route) => route.fulfill({ contentType: 'text/html; charset=utf-8', body: oldPage }));
        await page.goto(`${kit}/old-styles`);
        await page.evaluate(() => document.fonts.ready);
        differences(current, await page.evaluate(readStyles), where, againstOld, partsAgainstOld);
        await page.unroute(`${kit}/old-styles`);
      }
      await context.close();
    }
  }
  await browser.close();
}

/** The class names the six stylesheets of the kit give rules to. */
function carriedClasses() {
  const names = new Set();
  for (const file of kitFiles) {
    const css = readFileSync(new URL(`../src/styles/${file}.css`, import.meta.url), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
    for (const [, prelude] of css.matchAll(/([^{};]+)\{/g)) {
      if (prelude.trim().startsWith('@')) {
        continue;
      }
      for (const [, name] of prelude.matchAll(/\.([a-zA-Z][\w-]*)/g)) {
        names.add(name);
      }
    }
  }
  return [...names];
}

const carried = carriedClasses();
const lines = (found) => [...found].sort((a, b) => b[1].count - a[1].count).map(([key, entry]) => `${entry.count} | ${key} | ${entry.where}`);
const report = {
  compared,
  differentFromOld: lines(againstOld),
  partsDifferentFromOldGlobal: lines(partsAgainstOld),
  movedByLateStylesheets: lines(lateMoves),
  carriedClassesNotShown: carried.filter((name) => !seen.has(name)),
};
writeFileSync(process.argv[2] ?? 'old-styles.json', JSON.stringify(report, null, 2));
console.log(`elements compared ${compared}`);
console.log(`values different from the old stylesheet ${report.differentFromOld.length}`);
console.log(`values of parts with their own stylesheet, not in the old global one ${report.partsDifferentFromOldGlobal.length}`);
console.log(`values moved by a stylesheet loaded late ${report.movedByLateStylesheets.length}`);
console.log(`carried classes on no page: ${report.carriedClassesNotShown.join(' ') || 'none'}`);
