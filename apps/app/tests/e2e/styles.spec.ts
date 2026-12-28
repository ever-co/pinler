// SPDX-License-Identifier: Apache-2.0
import { expect, test } from './browser.ts';

const layers = ['theme', 'reset', 'tokens', 'kit', 'research', 'entry', 'assistant', 'parts', 'utilities'];

test('the order of the layers holds, whichever stylesheet loads first', async ({ page, openAs }) => {
  await openAs('key', '/projects/new');
  const link = page.locator('.sidebar').getByRole('link', { name: 'New project' });
  await expect(link).toHaveCSS('padding', '6px 8px');
  const sheets = await page.evaluate(() =>
    [...document.styleSheets].map(({ cssRules }) =>
      [...cssRules].flatMap((rule) => {
        if (rule instanceof CSSLayerStatementRule) return [...rule.nameList];
        return rule instanceof CSSLayerBlockRule ? [rule.name] : [];
      }),
    ),
  );
  expect(sheets.length).toBeGreaterThan(1);
  for (const names of sheets) {
    const inOrder = [...new Set(names)].filter((name) => layers.includes(name));
    expect(inOrder).toEqual(layers);
  }
});
