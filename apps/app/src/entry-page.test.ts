// SPDX-License-Identifier: Apache-2.0
import { readFileSync } from 'node:fs';
import { prePaintScript } from '@ever-pinler/kit-tokens/theme';
import { expect, test } from 'vitest';

const page = readFileSync(new URL('../index.html', import.meta.url), 'utf8');

test('the entry page applies the kept theme before the first paint, with the nonce the server fills in', () => {
  expect(page).toContain(`<script nonce="pinler-nonce">${prePaintScript()}</script>`);
  const head = page.slice(0, page.indexOf('</head>'));
  expect(head).toContain(prePaintScript());
});
