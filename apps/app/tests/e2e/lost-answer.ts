// SPDX-License-Identifier: Apache-2.0
// The way back from the server breaks once: it took the call, and the page never hears of it.
import type { Page } from '@playwright/test';

/** Loses the answer of the first POST to an address. Every later call goes through. */
export async function loseFirstAnswer(page: Page, address: string) {
  let isLost = false;
  await page.route(address, async (route) => {
    if (isLost || route.request().method() !== 'POST') return route.fallback();
    isLost = true;
    await route.fetch();
    return route.abort();
  });
}

/** How many runs or schedules a project has on the server. */
export async function countOf(page: Page, project: string, what: 'runs' | 'schedules'): Promise<number> {
  const kept: unknown[] = await (await page.request.get(`/api/v1/projects/${project}/${what}?limit=200`)).json();
  return kept.length;
}
