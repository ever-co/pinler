// SPDX-License-Identifier: Apache-2.0
// What the colours of charts have to keep, measured: contrast with the page, and the distance between two series for
// people with full colour sight, without red cones (protanopia) and without green cones (deuteranopia).
import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';

type Triple = readonly [number, number, number];
type Matrix = readonly [Triple, Triple, Triple];

const read = (file: string) => readFileSync(new URL(file, import.meta.url), 'utf8');

function colours(css: string): Record<string, string> {
  return Object.fromEntries([...css.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6});/g)].map(([, name = '', value = '']) => [name, value]));
}

function halves(file: string) {
  const [light = '', dark = ''] = read(file).split(/@media [^{]*prefers-color-scheme: dark\)/);
  return { light: colours(light), dark: colours(dark) };
}

const charts = halves('./charts.css');
const page = halves('./tokens.css');
const themes = ['light', 'dark'] as const;
type Theme = (typeof themes)[number];

const series = (theme: Theme) => [1, 2, 3, 4, 5, 6, 7, 8].map((slot) => charts[theme][`chart-${slot}`] ?? '');
const steps = (theme: Theme) => [1, 2, 3, 4, 5, 6, 7].map((step) => charts[theme][`chart-step-${step}`] ?? '');

function toLinear(channel: number) {
  if (channel <= 0.04045) return channel / 12.92;
  return ((channel + 0.055) / 1.055) ** 2.4;
}

function linear(colour: string): Triple {
  const at = (start: number) => toLinear(Number.parseInt(colour.slice(start, start + 2), 16) / 255);
  return [at(1), at(3), at(5)];
}

function times(matrix: Matrix, [first, second, third]: Triple): Triple {
  const row = (weights: Triple) => weights[0] * first + weights[1] * second + weights[2] * third;
  return [row(matrix[0]), row(matrix[1]), row(matrix[2])];
}

function luminance(colour: string) {
  const [red, green, blue] = linear(colour);
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

function contrast(one: string, other: string) {
  const [darker = 0, lighter = 0] = [luminance(one), luminance(other)].sort((left, right) => left - right);
  return (lighter + 0.05) / (darker + 0.05);
}

// Full colour blindness of two kinds, by Machado, Oliveira and Fernandes (2009), severity 1.
const protanopia: Matrix = [
  [0.152286, 1.052583, -0.204868],
  [0.114503, 0.786281, 0.099216],
  [-0.003882, -0.048116, 1.051998],
];
const deuteranopia: Matrix = [
  [0.367322, 0.860646, -0.227968],
  [0.280085, 0.672501, 0.047413],
  [-0.01182, 0.04294, 0.968881],
];
const everyColour: Matrix = [
  [1, 0, 0],
  [0, 1, 0],
  [0, 0, 1],
];

// OKLab, where the same distance looks about the same everywhere.
const toCones: Matrix = [
  [0.4122214708, 0.5363325363, 0.0514459929],
  [0.2119034982, 0.6806995451, 0.1073969566],
  [0.0883024619, 0.2817188376, 0.6299787005],
];
const toLab: Matrix = [
  [0.2104542553, 0.793617785, -0.0040720468],
  [1.9779984951, -2.428592205, 0.4505937099],
  [0.0259040371, 0.7827717662, -0.808675766],
];

function seen(colour: string, sight: Matrix): Triple {
  const [red, green, blue] = times(sight, linear(colour));
  const inside = (channel: number) => Math.min(1, Math.max(0, channel));
  const [long, middle, short] = times(toCones, [inside(red), inside(green), inside(blue)]);
  return times(toLab, [Math.cbrt(long), Math.cbrt(middle), Math.cbrt(short)]);
}

function distance(one: string, other: string, sight: Matrix) {
  const [lightness, red, blue] = seen(one, sight);
  const [otherLightness, otherRed, otherBlue] = seen(other, sight);
  return 100 * Math.hypot(lightness - otherLightness, red - otherRed, blue - otherBlue);
}

const distanceForColourBlind = (one: string, other: string) =>
  Math.min(distance(one, other, protanopia), distance(one, other, deuteranopia));

test('both sets name the same colours', () => {
  const named = (theme: Theme) => Object.keys(charts[theme]).sort();
  expect(named('dark')).toEqual(named('light'));
  expect(named('light')).toHaveLength(21);
});

test.each(themes)('every series stands out from the page and from a surface in %s', (theme) => {
  for (const colour of [...series(theme), charts[theme]['chart-rest'] ?? '']) {
    for (const ground of ['bg', 'surface']) expect(contrast(colour, page[theme][ground] ?? ''), `${colour} on ${ground}`).toBeGreaterThanOrEqual(3);
  }
});

test.each(themes)('neighbours stay apart for everybody in %s', (theme) => {
  const all = series(theme);
  for (const [slot, colour] of all.entries()) {
    const next = all[slot + 1];
    if (!next) continue;
    expect(distance(colour, next, everyColour), `${colour} and ${next}`).toBeGreaterThanOrEqual(15);
    expect(distanceForColourBlind(colour, next), `${colour} and ${next}`).toBeGreaterThanOrEqual(8);
  }
});

test.each(themes)('any two of the first five stay apart in %s, because lines cross', (theme) => {
  const first = series(theme).slice(0, 5);
  for (const [slot, colour] of first.entries()) {
    for (const other of first.slice(slot + 1)) {
      expect(distance(colour, other, everyColour), `${colour} and ${other}`).toBeGreaterThanOrEqual(15);
      expect(distanceForColourBlind(colour, other), `${colour} and ${other}`).toBeGreaterThanOrEqual(10);
    }
  }
});

test.each(themes)('the steps go one way in %s, and a number inside a cell can be read', (theme) => {
  const ground = page[theme].bg ?? '';
  const contrasts = steps(theme).map((step) => contrast(step, ground));
  expect(contrasts).toEqual([...contrasts].sort((left, right) => left - right));
  for (const [index, step] of steps(theme).entries()) {
    const ink = index < 4 ? 'chart-on-light-step' : 'chart-on-dark-step';
    expect(contrast(charts[theme][ink] ?? '', step), `${ink} on ${step}`).toBeGreaterThanOrEqual(4.5);
  }
  // Five groups with an order, as the positions of a list of results, take the upper five steps.
  expect(contrasts[2]).toBeGreaterThanOrEqual(2);
});
