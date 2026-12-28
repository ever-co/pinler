#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Writes `src/old-values.json`: the colours, fonts, colour scheme and sizes of the old global stylesheet, and the
// widths at which the old frame changed (the global stylesheet and the account links). The widths at which single
// old screens change are left to the ports of those screens. Run it in a checkout that still holds the old web app:
//
//   node packages/kit/tokens/tools/old-values.mjs            writes the file
//   node packages/kit/tokens/tools/old-values.mjs --print    prints what it would write, for the test
import { readFileSync, writeFileSync } from 'node:fs';

const root = new URL('../../../../', import.meta.url);
const stylesheet = readFileSync(new URL('apps/web/src/app/globals.css', root), 'utf8');
const accountLinks = readFileSync(new URL('apps/web/src/components/sign-in-settings.module.css', root), 'utf8');

/** The declarations of the first block whose selector is exactly `selector`, outside any query unless one is named. */
function declarations(css, selector, query) {
  const inside = query ? css.slice(css.indexOf(query)) : css;
  const start = inside.search(new RegExp(`(^|\\n)\\s*${escape(selector)}\\s*\\{`));
  if (start < 0) throw new Error(`No block for ${selector}`);
  const body = inside.slice(inside.indexOf('{', start) + 1, inside.indexOf('}', start));
  return Object.fromEntries(
    body
      .split(';')
      .map((line) => line.trim())
      .filter(Boolean)
      .map((line) => [line.slice(0, line.indexOf(':')).trim(), line.slice(line.indexOf(':') + 1).trim()]),
  );
}

function escape(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s*');
}

function variables(block) {
  return Object.fromEntries(
    Object.entries(block)
      .filter(([name]) => name.startsWith('--'))
      .map(([name, value]) => [name.slice(2), value]),
  );
}

const firstLength = (value) => value.match(/\d+(\.\d+)?px/)[0];
const body = declarations(stylesheet, 'body');
const button = declarations(stylesheet, 'button,\n.button-link');
const field = declarations(stylesheet, "input:not([type='checkbox']),\nselect,\ntextarea");
const focus = declarations(stylesheet, 'summary:focus-visible');
const icon = declarations(stylesheet, 'svg');
const widths = [...stylesheet.matchAll(/@media \(max-width: (\d+)px\)/g), ...accountLinks.matchAll(/@media \(max-width: (\d+)px\)/g)]
  .map((match) => Number(match[1]));

const values = {
  from: ['apps/web/src/app/globals.css', 'apps/web/src/components/sign-in-settings.module.css'],
  fonts: variables(declarations(stylesheet, '@theme')),
  scheme: declarations(stylesheet, ':root')['color-scheme'],
  light: variables(declarations(stylesheet, ':root')),
  dark: variables(declarations(stylesheet, ':root', '@media (prefers-color-scheme: dark)')),
  sizes: {
    'text-size': firstLength(body.font),
    'text-line': body.font.match(/\/\s*([\d.]+)/)[1],
    'control-height': button['min-height'],
    'field-height': field['min-height'],
    'control-radius': button['border-radius'],
    'panel-radius': declarations(stylesheet, '.panel')['border-radius'],
    'focus-width': firstLength(focus.outline),
    'focus-offset': focus['outline-offset'],
    'icon-size': icon.width,
    'icon-stroke': icon['stroke-width'],
    'sidebar-width': firstLength(declarations(stylesheet, '.app-shell')['grid-template-columns']),
  },
  widths: [...new Set(widths)].sort((left, right) => left - right),
};

const text = `${JSON.stringify(values, null, 2)}\n`;
if (process.argv.includes('--print')) {
  process.stdout.write(text);
} else {
  writeFileSync(new URL('../src/old-values.json', import.meta.url), text);
}
