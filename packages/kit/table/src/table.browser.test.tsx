// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import { inEnglish } from '@ever-pinler/runtime-strings';
import { cleanup, render, screen, waitFor, within } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeAll, beforeEach, expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { type Column, DataTable, type Preset, type View } from './index.ts';

// These tests press many times each. On a machine that builds beside them a press alone can take seconds, so the limit is
// there to end a test that hangs and says nothing about how fast the table is.
vi.setConfig({ testTimeout: 40_000 });

interface Page {
  id: string;
  path: string;
  clicks: number | null;
  kind: string;
}

const columns: Column<Page>[] = [
  { id: 'path', label: 'Page', value: (page) => page.path, always: true, filterable: true },
  { id: 'clicks', label: 'Clicks', value: (page) => page.clicks, kind: 'number', filterable: true },
  { id: 'kind', label: 'Kind', value: (page) => page.kind, kind: 'choice', filterable: true },
];

const pages: Page[] = [
  { id: '1', path: '/pricing', clicks: 40, kind: 'Product' },
  { id: '2', path: '/blog/one', clicks: 120, kind: 'Blog' },
  { id: '3', path: '/blog/two', clicks: null, kind: 'Blog' },
  { id: '4', path: '/about', clicks: 3, kind: 'Company' },
];

const many = (count: number): Page[] =>
  Array.from({ length: count }, (_none, index) => ({ id: String(index), path: `/page-${index + 1}`, clicks: index, kind: 'Blog' }));

const copied = vi.fn<(text: string) => Promise<void>>();
beforeAll(() => kitTexts.load());
beforeEach(async () => {
  await page.viewport(1280, 900);
  copied.mockReset().mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: copied } });
});
afterEach(cleanup);

const names = () => [...document.querySelectorAll('tbody th[scope=row]')].map((cell) => cell.textContent);

function Wide(props: { rows?: readonly Page[]; more?: Partial<Parameters<typeof DataTable<Page>>[0]> }) {
  return (
    <div>
      <DataTable label="Pages" rows={props.rows ?? pages} columns={columns} rowId={(page) => page.id} formats={inEnglish} {...props.more} />
    </div>
  );
}

test('a header sorts numbers largest first, then the other way, then as listed', async () => {
  render(() => <Wide />);
  const head = screen.getByRole('columnheader', { name: /Clicks/ });
  await userEvent.click(within(head).getByRole('button'));
  expect(head.getAttribute('aria-sort')).toBe('descending');
  expect(names()).toEqual(['/blog/one', '/pricing', '/about', '/blog/two']);
  await userEvent.click(within(head).getByRole('button'));
  expect(names()).toEqual(['/about', '/pricing', '/blog/one', '/blog/two']);
  await userEvent.click(within(head).getByRole('button'));
  expect(head.getAttribute('aria-sort')).toBe('none');
  expect(names()).toEqual(['/pricing', '/blog/one', '/blog/two', '/about']);
});

test('a missing number shows a dash and is never 0', () => {
  render(() => <Wide />);
  const row = screen.getByRole('rowheader', { name: '/blog/two' }).closest('tr');
  expect(row?.textContent).toBe('/blog/two—Blog');
});

test('filters narrow the rows, show as chips and go away together', async () => {
  render(() => <Wide />);
  await userEvent.click(screen.getByRole('button', { name: 'Filter' }));
  await userEvent.click(await screen.findByRole('checkbox', { name: 'Blog' }));
  expect(names()).toEqual(['/blog/one', '/blog/two']);
  await userEvent.type(screen.getByRole('searchbox', { name: 'Contains' }), 'two');
  expect(names()).toEqual(['/blog/two']);
  await userEvent.keyboard('{Escape}');
  expect(screen.getByText('Kind: Blog')).toBeTruthy();
  expect(screen.getByText('Page: two')).toBeTruthy();
  await userEvent.click(screen.getByRole('button', { name: 'Remove the filter Page' }));
  expect(names()).toEqual(['/blog/one', '/blog/two']);
  await userEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
  expect(names()).toHaveLength(4);
});

test('a filter that matches nothing says so and offers to clear', async () => {
  render(() => <Wide more={{ view: { columns: ['path', 'clicks'], filters: [{ column: 'clicks', kind: 'range', from: 1000 }] } }} />);
  expect(screen.getByText('No rows match these filters.')).toBeTruthy();
  expect(screen.getByText('Clicks: 1,000 or more')).toBeTruthy();
});

test('rows are selected one by one, as a range with shift, or all at once, and an action gets them', async () => {
  const run = vi.fn<(rows: readonly Page[]) => void>();
  render(() => <Wide more={{ selectable: true, bulkActions: [{ id: 'track', label: 'Track', run }] }} />);
  await userEvent.click(screen.getByRole('checkbox', { name: 'Select /pricing' }));
  await userEvent.keyboard('{Shift>}');
  await userEvent.click(screen.getByRole('checkbox', { name: 'Select /blog/two' }));
  await userEvent.keyboard('{/Shift}');
  expect(screen.getByText('3 rows selected')).toBeTruthy();
  const all = screen.getByRole('checkbox', { name: 'Select all rows' }) as HTMLInputElement;
  expect(all.indeterminate).toBe(true);
  await userEvent.click(screen.getByRole('button', { name: 'Track' }));
  expect(run.mock.calls[0]?.[0].map(({ path }) => path)).toEqual(['/pricing', '/blog/one', '/blog/two']);
  await userEvent.click(all);
  expect(screen.getByText('4 rows selected')).toBeTruthy();
  await userEvent.click(screen.getByRole('button', { name: 'Clear selection' }));
  expect(screen.queryByText('4 rows selected')).toBeNull();
});

test('the box for all rows waits until there are rows to pick', async () => {
  const [rows, setRows] = createSignal<readonly Page[]>([]);
  render(() => <Wide rows={rows()} more={{ selectable: true, loading: rows().length === 0 }} />);
  const all = screen.getByRole('checkbox', { name: 'Select all rows' }) as HTMLInputElement;
  expect(all.disabled).toBe(true);
  setRows(pages);
  await waitFor(() => expect(all.disabled).toBe(false));
  await userEvent.click(all);
  expect(screen.getByText('4 rows selected')).toBeTruthy();
});

test('copy puts the shown columns of the selected rows on the clipboard', async () => {
  render(() => <Wide more={{ selectable: true }} />);
  await userEvent.click(screen.getByRole('checkbox', { name: 'Select /blog/one' }));
  await userEvent.click(screen.getByRole('button', { name: 'Copy rows' }));
  expect(copied).toHaveBeenCalledWith('Page\tClicks\tKind\r\n/blog/one\t120\tBlog');
});

test('a column can be hidden, and the name of a row cannot', async () => {
  render(() => <Wide />);
  await userEvent.click(screen.getByRole('button', { name: 'Columns' }));
  expect(screen.queryByRole('checkbox', { name: 'Page' })).toBeNull();
  await userEvent.click(await screen.findByRole('checkbox', { name: 'Kind' }));
  expect(screen.queryByRole('columnheader', { name: /Kind/ })).toBeNull();
});

test('a view is saved under a name and comes back', async () => {
  function Saving() {
    const [presets, setPresets] = createSignal<Preset[]>([]);
    const [view, setView] = createSignal<View>({ columns: ['path', 'clicks', 'kind'], filters: [] });
    return (
      <Wide
        more={{
          view: view(),
          onView: setView,
          presets: presets(),
          onSavePreset: (name, saved) => setPresets([{ id: name, name, view: saved, saved: true }]),
          onRemovePreset: () => setPresets([]),
        }}
      />
    );
  }
  render(() => <Saving />);
  const head = screen.getByRole('columnheader', { name: /Clicks/ });
  await userEvent.click(within(head).getByRole('button'));
  await userEvent.click(screen.getByRole('button', { name: 'Views' }));
  await userEvent.type(await screen.findByRole('textbox', { name: 'Name of the view' }), 'Most clicks');
  await userEvent.click(screen.getByRole('button', { name: 'Save this view' }));
  await userEvent.click(await screen.findByRole('button', { name: 'All columns, no filter' }));
  expect(names()[0]).toBe('/pricing');
  await userEvent.click(screen.getByRole('button', { name: 'Most clicks' }));
  expect(names()[0]).toBe('/blog/one');
  await userEvent.click(screen.getByRole('button', { name: 'Remove Most clicks' }));
  expect(screen.queryByRole('button', { name: 'Most clicks' })).toBeNull();
});

test('ten thousand rows draw only those in sight and reach the last one', async () => {
  render(() => <Wide rows={many(10_000)} />);
  const table = screen.getByRole('table', { name: 'Pages' });
  expect(table.getAttribute('aria-rowcount')).toBe('10001');
  expect(names().length).toBeLessThan(60);
  const region = screen.getByRole('region', { name: 'Pages' });
  region.scrollTop = region.scrollHeight;
  await waitFor(() => expect(names().at(-1)).toBe('/page-10000'));
  expect(names().length).toBeLessThan(60);
  const last = screen.getByRole('rowheader', { name: '/page-10000' }).closest('tr');
  expect(last?.getAttribute('aria-rowindex')).toBe('10001');
});

test('the pages of the API are turned with their count', async () => {
  const turned = vi.fn<(offset: number) => void>();
  render(() => <Wide rows={many(50)} more={{ paging: { offset: 50, limit: 50, total: 137, onOffset: turned } }} />);
  expect(screen.getByText('Rows 51 to 100 of 137')).toBeTruthy();
  await userEvent.click(screen.getByRole('button', { name: 'Next' }));
  await userEvent.click(screen.getByRole('button', { name: 'Previous' }));
  expect(turned.mock.calls).toEqual([[100], [0]]);
});

test('a list that only says whether more follow', () => {
  render(() => <Wide rows={many(10)} more={{ paging: { offset: 0, limit: 10, hasMore: false, onOffset: () => undefined } }} />);
  expect(screen.getByText('Rows 1 to 10')).toBeTruthy();
  expect((screen.getByRole('button', { name: 'Next' }) as HTMLButtonElement).disabled).toBe(true);
});

test('at phone width every row is a card, fifty at a time', async () => {
  await page.viewport(375, 800);
  render(() => <Wide rows={many(120)} />);
  // The browser tells the table its width after it has drawn, and a busy WebKit took more than the usual second for it.
  const more = await screen.findByRole('button', { name: 'Show 50 more' }, { timeout: 20_000 });
  expect(names()).toHaveLength(50);
  expect(screen.getByRole('combobox', { name: 'Sort by' })).toBeTruthy();
  await userEvent.click(more);
  expect(names()).toHaveLength(100);
  await userEvent.click(screen.getByRole('button', { name: 'Show 20 more' }));
  expect(names()).toHaveLength(120);
});

test('without rows, the table says so', () => {
  render(() => <Wide rows={[]} more={{ empty: 'No pages are tracked yet.' }} />);
  expect(screen.getByText('No pages are tracked yet.')).toBeTruthy();
});
