// SPDX-License-Identifier: Apache-2.0
import { describe, expect, test } from 'vitest';
import { clampWidth, growth, PANEL_WIDTH, toggled, widestIn, widthForKey } from './place.ts';

describe('the place', () => {
  test('the shortcut closes an open chat and opens a closed one where it stood last', () => {
    expect(toggled('left', 'left')).toBe('closed');
    expect(toggled('closed', 'left')).toBe('left');
    expect(toggled('closed', 'closed')).toBe('right');
    expect(toggled('closed', undefined)).toBe('right');
  });
});

describe('the width', () => {
  test('is a whole step inside its bounds and inside half the window', () => {
    expect(clampWidth(10)).toBe(PANEL_WIDTH.min);
    expect(clampWidth(9_000)).toBe(PANEL_WIDTH.max);
    expect(clampWidth('wide')).toBe(PANEL_WIDTH.default);
    expect(clampWidth(410)).toBe(416);
    expect(clampWidth(600, 1_000)).toBe(496);
    expect(widestIn(500)).toBe(PANEL_WIDTH.min);
  });

  test('grows towards the page, whichever side the chat stands on', () => {
    expect(growth('left', false)).toBe(1);
    expect(growth('right', false)).toBe(-1);
    expect(growth('left', true)).toBe(-1);
    const grows = growth('right', false);
    expect(widthForKey('ArrowLeft', false, grows, 400, 640)).toBe(416);
    expect(widthForKey('ArrowLeft', true, grows, 400, 640)).toBe(464);
    expect(widthForKey('Home', false, grows, 400, 640)).toBe(PANEL_WIDTH.min);
    expect(widthForKey('End', false, grows, 400, 608)).toBe(608);
    expect(widthForKey('Enter', false, grows, 400, 640)).toBeUndefined();
  });
});
