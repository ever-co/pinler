// SPDX-License-Identifier: Apache-2.0
import { describe, expect, it } from 'vitest';
import { csvOf, jsonOf, rowsOf } from './file.ts';

describe('the result of a run as a file', () => {
  it('takes a list of rows, or one row, and nothing else', () => {
    expect(rowsOf([{ url: 'https://example.com/' }])).toEqual([{ url: 'https://example.com/' }]);
    expect(rowsOf({ email: 'ada@example.com' })).toEqual([{ email: 'ada@example.com' }]);
    expect(rowsOf([])).toBeUndefined();
    expect(rowsOf(['menu', 'contact'])).toBeUndefined();
    expect(rowsOf('a sentence')).toBeUndefined();
    expect(rowsOf(null)).toBeUndefined();
  });

  it('names every column any row has, and writes lists and objects as JSON', () => {
    const csv = csvOf([{ url: 'https://example.com/', score: 3 }, { url: 'https://example.com/a', tags: ['menu'] }]);
    const lines = ['"url","score","tags"', '"https://example.com/","3",""', '"https://example.com/a","","[""menu""]"'];
    expect(csv).toBe(`\uFEFF${lines.join('\r\n')}\r\n`);
  });

  it('keeps a text that would run as a formula from running', () => {
    expect(csvOf([{ name: '=SUM(A1)' }])).toContain(`"'=SUM(A1)"`);
  });

  it('lays out JSON as the server does', () => {
    expect(jsonOf([{ url: 'https://example.com/' }])).toBe('[\n  {\n    "url": "https://example.com/"\n  }\n]');
  });
});
