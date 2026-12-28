// SPDX-License-Identifier: Apache-2.0
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, test } from 'vitest';
import { widths } from './index.ts';
import old from './old-values.json';

// Read from the disk: the test runner hands every stylesheet over empty.
const tokens = readFileSync(new URL('./tokens.css', import.meta.url), 'utf8');

/** The text between the braces that follow `marker`, inner braces included. */
function block(css: string, marker: string): string {
  const start = css.indexOf(marker);
  if (start < 0) throw new Error(`tokens.css has no ${marker}`);
  const open = css.indexOf('{', start);
  let depth = 0;
  for (let at = open; at < css.length; at += 1) {
    if (css[at] === '{') depth += 1;
    if (css[at] === '}') depth -= 1;
    if (depth === 0) return css.slice(open + 1, at);
  }
  throw new Error(`The block of ${marker} does not end`);
}

/** The custom properties written directly in a block, without those of the blocks inside it. */
function properties(css: string): Record<string, string> {
  const flat = css.replace(/\{[^{}]*\}/g, '');
  const found = [...flat.matchAll(/--([\w-]+(?:-\*)?):\s*([^;]+);/g)];
  return Object.fromEntries(found.map(([, name, value]) => [name, value?.replace(/\s+/g, ' ').trim() ?? '']));
}

function schemeOf(css: string) {
  const flat = css.replace(/\{[^{}]*\}/g, '');
  return flat.match(/(?:^|[\s;])color-scheme:\s*([^;]+);/)?.[1];
}

const isColour = (value: string) => /^#[0-9a-f]{6}$/.test(value);
const theme = properties(block(tokens, '@theme {'));
const utilities = properties(block(tokens, '@theme inline {'));
const layer = block(tokens, '@layer tokens {');
const lightBlock = block(layer, ':root {');
const light = properties(lightBlock);
const systemDarkBlock = block(block(layer, '@media (prefers-color-scheme: dark) {'), ":root:not([data-theme='light']) {");
const chosenDarkBlock = block(layer, ":root[data-theme='dark'] {");
const dark = properties(systemDarkBlock);
const colourNames = Object.keys(light).filter((name) => isColour(light[name] ?? ''));

function toLinear(channel: number) {
  if (channel <= 0.04045) return channel / 12.92;
  return ((channel + 0.055) / 1.055) ** 2.4;
}

function luminance(colour: string) {
  const at = (start: number) => toLinear(Number.parseInt(colour.slice(start, start + 2), 16) / 255);
  return 0.2126 * at(1) + 0.7152 * at(3) + 0.0722 * at(5);
}

function contrast(one: string, other: string) {
  const [darker = 0, lighter = 0] = [luminance(one), luminance(other)].sort((left, right) => left - right);
  return (lighter + 0.05) / (darker + 0.05);
}

const sets = { light, dark } as const;
const surfaces = ['bg', 'surface', 'subtle', 'tint', 'sidebar'];
const neutrals = [...surfaces, 'text', 'secondary', 'muted', 'border', 'ink', 'on-ink', 'ring'];

test('both sets hold the same colours, and the dark one is written twice alike', () => {
  expect(colourNames.sort()).toEqual(Object.keys(dark).sort());
  expect(colourNames).toHaveLength(18);
  expect(properties(chosenDarkBlock)).toEqual(dark);
  expect(schemeOf(lightBlock)).toBe('light');
  expect(schemeOf(systemDarkBlock)).toBe('dark');
  expect(schemeOf(chosenDarkBlock)).toBe('dark');
});

test.each(Object.keys(sets))('the words of every role read on every surface in %s', (name) => {
  const set = sets[name as keyof typeof sets];
  for (const ground of surfaces) {
    for (const ink of ['text', 'secondary', 'muted', 'accent', 'error', 'good']) {
      const ratio = contrast(set[ink] ?? '', set[ground] ?? '');
      expect(ratio, `${ink} on ${ground}`).toBeGreaterThanOrEqual(4.5);
    }
  }
  expect(contrast(set['on-ink'] ?? '', set.ink ?? ''), 'on-ink on ink').toBeGreaterThanOrEqual(4.5);
  expect(contrast(set.ring ?? '', set.bg ?? ''), 'ring on bg').toBeGreaterThanOrEqual(3);
  expect(contrast(set['entry-ink'] ?? '', set['entry-backdrop'] ?? ''), 'login introduction').toBeGreaterThanOrEqual(7);
  for (const ground of surfaces) {
    expect(contrast(set['brand-ring'] ?? '', set[ground] ?? ''), 'brand ring on ' + ground).toBeGreaterThanOrEqual(3);
  }
});

test.each(Object.keys(sets))('the surfaces, borders and words are grey in %s, never tinted', (name) => {
  const set = sets[name as keyof typeof sets];
  for (const role of neutrals) {
    const colour = set[role] ?? '';
    const channels = [1, 3, 5].map((start) => Number.parseInt(colour.slice(start, start + 2), 16));
    expect(Math.max(...channels) - Math.min(...channels), `${role} ${colour}`).toBeLessThanOrEqual(12);
  }
});

test('the dark page is black: the window behind it and the page itself are the darkest greys', () => {
  expect(luminance(dark.sidebar ?? '')).toBeLessThan(0.005);
  expect(luminance(dark.bg ?? '')).toBeLessThan(0.01);
  expect(luminance(light.bg ?? '')).toBe(1);
});

test('both font stacks are the ones of the Ever apps, and there is no other', () => {
  const fontNames = Object.keys(theme).filter((name) => name.startsWith('font-'));
  expect(fontNames.sort()).toEqual(['font-mono', 'font-sans']);
  expect(theme['font-sans']?.startsWith('ui-sans-serif, system-ui,')).toBe(true);
  expect(theme['font-mono']?.startsWith('ui-monospace,')).toBe(true);
});

test('the utilities read the same colours and no other', () => {
  const colours = Object.entries(utilities).filter(([name]) => name.startsWith('color-') && name !== 'color-*');
  const fromTokens = colours.filter(([name]) => !['color-transparent', 'color-current'].includes(name));
  expect(Object.fromEntries(fromTokens)).toEqual(Object.fromEntries(colourNames.map((name) => [`color-${name}`, `var(--${name})`])));
  expect(utilities['color-*']).toBe('initial');
});

test('the widths are the same for stylesheets and scripts', () => {
  const breakpoints = Object.entries(theme).filter(([name]) => name.startsWith('breakpoint-') && name !== 'breakpoint-*');
  const pixels = breakpoints.map(([, value]) => Number.parseInt(value, 10)).sort((left, right) => left - right);
  expect(pixels).toEqual(Object.values(widths).sort((left, right) => left - right));
  expect(theme['breakpoint-*']).toBe('initial');
  for (const [name, value] of Object.entries(widths)) expect(theme[`breakpoint-${name}`], name).toBe(`${value}px`);
});

// The old app's look, kept as the record of what this kit replaced. The day the old app leaves, this test leaves with it.
test('the record of the old look is still what the tool reads from the old stylesheet', () => {
  const tool = fileURLToPath(new URL('../tools/old-values.mjs', import.meta.url));
  const printed = execFileSync(process.execPath, [tool, '--print'], { encoding: 'utf8' });
  expect(JSON.parse(printed)).toEqual(old);
});
