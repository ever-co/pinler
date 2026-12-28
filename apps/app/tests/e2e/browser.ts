// SPDX-License-Identifier: Apache-2.0
import { test as base, type BrowserContext, expect, type Page, type Request } from '@playwright/test';
import type { Scene } from '../stand-in/state.ts';

const standIn = `http://127.0.0.1:${process.env.PINLER_STAND_IN_PORT ?? 24411}`;
// The stand-in, or the running server the desktop tests are pointed at (`playwright.desktop.config.ts`).
const server = process.env.PINLER_DESKTOP_URL ?? standIn;

interface Fixtures {
  /** Who is in front of the screen. Every test has a server state of its own. */
  openAs: (scene: Scene, address?: string) => Promise<void>;
  /** Errors the page reported, and anything it asked of another site. A test that expects one empties the list. */
  problems: string[];
}

/** The scripts the page asked for and has not received yet: the screens it is loading. */
function scriptsLoading(page: Page): Set<Request> {
  const loading = new Set<Request>();
  page.on('request', (request) => {
    if (request.resourceType() === 'script') loading.add(request);
  });
  page.on('requestfinished', (request) => loading.delete(request));
  page.on('requestfailed', (request) => loading.delete(request));
  return loading;
}

const pause = (milliseconds: number) => new Promise((done) => setTimeout(done, milliseconds));

/**
 * Waits until the page has loaded the screens it started to load. WebKit reports a module script that a page was still
 * importing when the next address, a reload or a page the app opens itself replaced it as an error of the page. A page
 * asks for its screen only once it has read the session, so the page counts as settled after a quarter of a second
 * without a script in flight. A page that keeps loading is left after ten seconds.
 */
async function settled(loading: Set<Request>) {
  const end = Date.now() + 10_000;
  let quietSince = Date.now();
  while (Date.now() < end) {
    if (loading.size > 0) quietSince = Date.now();
    if (Date.now() - quietSince >= 250) return;
    await pause(50);
  }
}

/** Gives a browser a server state of its own. `openAs` does it for the page of a test. */
export async function enterScene(context: BrowserContext, scene: Scene, id: string) {
  await context.addCookies([{ name: 'stand_in', value: `${scene}.${id}`, url: server }]);
}

export const test = base.extend<Fixtures>({
  // An address or a reload waits for the page before it, and the page it opens has its screens before the test goes on.
  page: async ({ page }, use) => {
    const loading = scriptsLoading(page);
    const goto = page.goto.bind(page);
    const reload = page.reload.bind(page);
    page.goto = async (...args) => {
      await settled(loading);
      const answer = await goto(...args);
      await settled(loading);
      return answer;
    };
    page.reload = async (...args) => {
      await settled(loading);
      const answer = await reload(...args);
      await settled(loading);
      return answer;
    };
    await use(page);
  },
  problems: [
    async ({ page }, use) => {
      const problems: string[] = [];
      page.on('pageerror', (error) => problems.push(error.message));
      page.on('console', (message) => {
        const isRefusedCall = message.text().startsWith('Failed to load resource');
        if (message.type() === 'error' && !isRefusedCall) problems.push(message.text());
      });
      page.on('request', (request) => {
        const isOwn = request.url().startsWith(server) || request.url().startsWith('data:');
        if (!isOwn) problems.push(`Loaded from another site: ${request.url()}`);
      });
      await use(problems);
      expect(problems).toEqual([]);
    },
    { auto: true },
  ],
  openAs: async ({ page, context }, use, testInfo) => {
    await use(async (scene, address = '/') => {
      await enterScene(context, scene, `${testInfo.testId}-${testInfo.repeatEachIndex}`);
      await page.goto(address);
    });
  },
});
export { expect };
