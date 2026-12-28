// SPDX-License-Identifier: Apache-2.0
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { downloadFile, toCsv } from '../index.ts';
import { goldenRows } from './table.golden.ts';
import goldenAddress from './table.golden.csv?url';

const clicked = vi.fn<(link: HTMLAnchorElement) => void>();

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function click(this: HTMLAnchorElement) {
    clicked(this);
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  clicked.mockReset();
});

async function bytesAt(address: string): Promise<Uint8Array> {
  const answer = await fetch(address);
  return new Uint8Array(await answer.arrayBuffer());
}

test('a saved table has the bytes of the old file, the mark at its start included', async () => {
  downloadFile('report.csv', toCsv(goldenRows), 'text/csv;charset=utf-8');
  const link = clicked.mock.calls[0]?.[0];
  if (!link) throw new Error('Nothing was saved.');
  expect(link.download).toBe('report.csv');
  const saved = await bytesAt(link.href);
  expect(Array.from(saved.slice(0, 3))).toEqual([0xef, 0xbb, 0xbf]);
  expect(saved).toEqual(await bytesAt(goldenAddress));
});

test('the address of the file is given back after a second', () => {
  const giveBack = vi.spyOn(URL, 'revokeObjectURL');
  downloadFile('brief.json', '{}', 'application/json');
  const address = clicked.mock.calls[0]?.[0].href;
  vi.advanceTimersByTime(999);
  expect(giveBack).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(giveBack).toHaveBeenCalledWith(address);
});
