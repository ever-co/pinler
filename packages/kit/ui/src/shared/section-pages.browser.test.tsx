// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';
import { SectionPages } from '../index.ts';

afterEach(cleanup);

const pages = [
  { href: '/projects/example-shop/site-data', label: 'Search performance' },
  { href: '/projects/example-shop/site-data/next', label: 'What to do next' },
  { href: '/projects/example-shop/site-data/indexing', label: 'Indexing' },
  { href: '/projects/example-shop/site-data/visits', label: 'Visits' },
  { href: '/projects/example-shop/site-data/sources', label: 'Sources' },
];
const last = pages[4]?.href;

/** Whether the whole link stands inside the row, where a person sees it. */
function isSeen(link: HTMLElement) {
  const row = screen.getByRole('navigation').getBoundingClientRect();
  const box = link.getBoundingClientRect();
  return box.left >= row.left && box.right <= row.right;
}

test('names every page of the section as a link inside the app, and marks the open one', () => {
  render(() => <SectionPages label="Parts of the section" pages={pages} open={last} />);
  const links = screen.getAllByRole('link');
  expect(links.map((link) => link.getAttribute('href'))).toEqual(pages.map((page) => page.href));
  expect(links.every((link) => link.hasAttribute('link'))).toBe(true);
  expect(links.filter((link) => link.getAttribute('aria-current') === 'page').map((link) => link.textContent)).toEqual(['Sources']);
});

test('marks nothing on a page the row does not name', () => {
  render(() => <SectionPages label="Parts of the section" pages={pages} />);
  expect(screen.getAllByRole('link').some((link) => link.getAttribute('aria-current') === 'page')).toBe(false);
});

test('pages under "More" stand in its menu, and the open one stands in the row', async () => {
  const [open, setOpen] = createSignal(pages[0]?.href);
  render(() => (
    <SectionPages
      label="Parts of the section"
      pages={pages.slice(0, 2)}
      more={{ label: 'More', pages: pages.slice(2) }}
      open={open()}
    />
  ));
  const inRow = () => screen.getAllByRole('link').map((link) => link.textContent);
  const inMenu = async () => (await screen.findAllByRole('menuitem')).map((entry) => entry.textContent);
  expect(inRow()).toEqual(['Search performance', 'What to do next']);
  await userEvent.click(screen.getByRole('button', { name: 'More' }));
  expect(await inMenu()).toEqual(['Indexing', 'Visits', 'Sources']);
  await userEvent.keyboard('{Escape}');
  setOpen(last);
  await expect.poll(inRow).toEqual(['Search performance', 'What to do next', 'Sources']);
  expect(screen.getByRole('link', { name: 'Sources' }).getAttribute('aria-current')).toBe('page');
  await userEvent.click(screen.getByRole('button', { name: 'More' }));
  expect(await inMenu()).toEqual(['Indexing', 'Visits']);
});

test('without another page there is no "More"', () => {
  render(() => (
    <SectionPages label="Parts of the section" pages={pages.slice(0, 4)} more={{ label: 'More', pages: pages.slice(4) }} open={last} />
  ));
  expect(screen.getByRole('link', { name: 'Sources' })).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'More' })).toBeNull();
});

test('a row wider than the screen shows the open page, and follows it', async () => {
  const [open, setOpen] = createSignal(last);
  render(() => (
    <div style={{ width: '240px' }}>
      <SectionPages label="Parts of the section" pages={pages} open={open()} />
    </div>
  ));
  const first = screen.getByRole('link', { name: 'Search performance' });
  const sources = screen.getByRole('link', { name: 'Sources' });
  await expect.poll(() => isSeen(sources)).toBe(true);
  expect(isSeen(first)).toBe(false);
  setOpen(pages[0]?.href);
  await expect.poll(() => isSeen(first)).toBe(true);
  expect(first.getAttribute('aria-current')).toBe('page');
  expect(sources.getAttribute('aria-current')).toBe('false');
});

/** The fade follows the scroll with the next drawn frame, which can take WebKit seconds beside other work. */
const drawn = { timeout: 5_000 };

/** How far the row fades at each edge, in pixels. */
function fadeOf(row: HTMLElement) {
  const style = getComputedStyle(row);
  return ['--fade-start', '--fade-end'].map((edge) => Number.parseFloat(style.getPropertyValue(edge)));
}

test('an edge that cuts the row fades, and an edge with nothing behind it is sharp', { timeout: 20_000 }, async () => {
  render(() => (
    <div style={{ width: '240px' }}>
      <SectionPages label="Parts of the section" pages={pages} open={pages[0]?.href} />
    </div>
  ));
  const row = screen.getByRole('navigation');
  await expect.poll(() => fadeOf(row), drawn).toEqual([0, 32]);
  row.scrollLeft = 100;
  await expect.poll(() => fadeOf(row), drawn).toEqual([32, 32]);
  row.scrollLeft = row.scrollWidth;
  await expect.poll(() => fadeOf(row), drawn).toEqual([32, 0]);
});

test('a row that fits has no fade', () => {
  render(() => (
    <div style={{ width: '900px' }}>
      <SectionPages label="Parts of the section" pages={pages} open={last} />
    </div>
  ));
  expect(fadeOf(screen.getByRole('navigation'))).toEqual([0, 0]);
});
