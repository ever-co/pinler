// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import { inEnglish } from '@ever-pinler/runtime-strings';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeAll, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';
import {
  BarList,
  daysOf,
  HeatGrid,
  LineChart,
  PositionChart,
  ShareBar,
  shares,
  SparkLine,
  StackedBars,
  StatTile,
} from './index.ts';

beforeAll(() => kitTexts.load());
afterEach(cleanup);

const days = daysOf({ from: '2026-12-01', to: '2026-12-05' });
const clicks = [12, null, 0, 30, 41];

function drawLine(more: Partial<Parameters<typeof LineChart>[0]> = {}) {
  return render(() => (
    <div>
      <LineChart
        title="Clicks"
        days={days}
        formats={inEnglish}
        series={[
          { id: 'clicks', label: 'Clicks', values: clicks },
          { id: 'before', label: 'The days before', values: [10, 11, 12, 13, 14], tone: 'rest' },
        ]}
        {...more}
      />
    </div>
  ));
}

// The drawing area appears once the chart has measured its width; a loaded WebKit took more than the default second
// (develop a5176c6, cluster check), so the wait is longer than the default.
async function slider() {
  return await screen.findByRole('slider', { name: 'Clicks' }, { timeout: 10_000 });
}

test('the keyboard walks the days and hears every value, a missing day included', async () => {
  drawLine();
  const places = await slider();
  expect(places.hasAttribute('aria-describedby')).toBe(false);
  expect(places.getAttribute('aria-valuetext')).toBe('Dec 5, 2026. Clicks 41. The days before 14');
  await userEvent.click(places);
  await userEvent.keyboard('{Home}');
  expect(places.getAttribute('aria-valuetext')).toBe('Dec 1, 2026. Clicks 12. The days before 10');
  await userEvent.keyboard('{ArrowRight}');
  expect(places.getAttribute('aria-valuetext')).toBe('Dec 2, 2026. Clicks Not measured. The days before 11');
  await userEvent.keyboard('{ArrowRight}');
  expect(places.getAttribute('aria-valuetext')).toBe('Dec 3, 2026. Clicks 0. The days before 12');
  await userEvent.keyboard('{End}');
  expect(places.getAttribute('aria-valuenow')).toBe('4');
});

test('the tooltip shows the values of the place the pointer is over', async () => {
  drawLine();
  const places = await slider();
  const box = places.getBoundingClientRect();
  await userEvent.hover(places, { position: { x: box.width - 20, y: box.height / 2 } });
  const tip = places.querySelector('foreignObject');
  expect(tip?.textContent).toContain('Dec 5, 2026');
  expect(tip?.textContent).toContain('41');
});

test('dragging over some days picks them, and the keyboard does the same', async () => {
  const picked: string[] = [];
  drawLine({ onZoom: (first, last) => picked.push(`${first} to ${last}`) });
  const places = await slider();
  const how = document.getElementById(places.getAttribute('aria-describedby') ?? '');
  expect(how?.textContent).toContain('hold Shift with the arrows');
  await userEvent.click(places);
  await userEvent.keyboard('{Home}{Shift>}{ArrowRight}{ArrowRight}{/Shift}{Enter}');
  expect(picked).toEqual([`${days[0]} to ${days[2]}`]);
  await userEvent.keyboard('{Home}{Shift>}{ArrowRight}{/Shift}{Escape}{Enter}');
  expect(picked).toHaveLength(1);
});

test('a pick ends when the keyboard leaves the chart', async () => {
  const picked: string[] = [];
  drawLine({ onZoom: (first, last) => picked.push(`${first} to ${last}`) });
  const places = await slider();
  await userEvent.click(places);
  const drawn = places.querySelectorAll('svg rect').length;
  await userEvent.keyboard('{Home}{Shift>}{ArrowRight}{ArrowRight}{/Shift}');
  expect(places.querySelectorAll('svg rect')).toHaveLength(drawn + 1);
  places.blur();
  await expect.poll(() => places.querySelectorAll('svg rect').length).toBeLessThanOrEqual(drawn);
  places.focus();
  await userEvent.keyboard('{Enter}');
  expect(picked).toEqual([]);
});

test('a day nobody measured is hatched and not drawn as 0', async () => {
  drawLine();
  const places = await slider();
  expect(places.querySelectorAll('rect[fill^="url(#"]')).toHaveLength(1);
  expect(screen.getByText('Not measured')).toBeTruthy();
});

const marks = [
  { id: 'letter', day: '2026-12-02', words: 'Letter 12 went to 214 people' },
  { id: 'entry', day: '2026-12-04', words: 'Entry live on Example Directory' },
  { id: 'price', day: '2026-12-04', words: 'New prices', kind: 'note' as const },
  { id: 'outside', day: '2026-11-04', words: 'Before the first day' },
];

test('what happened on a day is said with its values, by the keys and in the tooltip', async () => {
  drawLine({ marks });
  const places = await slider();
  await userEvent.click(places);
  await userEvent.keyboard('{Home}{PageUp}');
  expect(places.getAttribute('aria-valuetext')).toBe(
    'Dec 2, 2026. Clicks Not measured. The days before 11. Letter 12 went to 214 people',
  );
  await userEvent.keyboard('{PageUp}');
  expect(places.getAttribute('aria-valuetext')).toBe(
    'Dec 4, 2026. Clicks 30. The days before 13. Entry live on Example Directory. New prices',
  );
  const tip = places.querySelector('foreignObject');
  expect([...(tip?.querySelectorAll('li') ?? [])].map((line) => line.textContent)).toEqual(['Entry live on Example Directory', 'New prices']);
  await userEvent.keyboard('{PageUp}');
  expect(places.getAttribute('aria-valuenow')).toBe('3');
  await userEvent.keyboard('{PageDown}');
  expect(places.getAttribute('aria-valuenow')).toBe('1');
  const hint = document.getElementById(places.getAttribute('aria-describedby') ?? '');
  expect(hint?.textContent).toBe('Page up and page down go to the days on which something happened.');
});

test('several marks of a day are one sign with their number, and the table has the words of each', async () => {
  drawLine({ marks });
  const places = await slider();
  const crowd = [...places.querySelectorAll('g > rect + text')].map((count) => count.textContent);
  expect(crowd).toEqual(['2']);
  expect(screen.getByText('What happened')).toBeTruthy();
  expect(screen.getByText('Note')).toBeTruthy();
  await userEvent.click(screen.getByRole('button', { name: 'Show as table' }));
  const rows = screen.getAllByRole('row').map((row) => [...row.children].map((cell) => cell.textContent));
  expect(rows[0]).toEqual(['Day', 'Clicks', 'The days before', 'What happened']);
  expect(rows[4]).toEqual(['Dec 4, 2026', '30', '13', 'Entry live on Example Directory; New prices']);
  expect(rows[5]?.at(-1)).toBe('');
});

test('the pointer among the signs means the nearest one', async () => {
  drawLine({ marks });
  const places = await slider();
  const box = places.getBoundingClientRect();
  const sign = places.querySelector('circle')?.getBoundingClientRect();
  if (!sign) throw new Error('No sign is drawn.');
  const x = sign.x + sign.width / 2 - box.x + 14;
  await userEvent.hover(places, { position: { x, y: sign.y + sign.height / 2 - box.y } });
  expect(places.getAttribute('aria-valuetext')).toContain('Letter 12');
});

test('without marks a page key goes a week and the table has no column for them', async () => {
  drawLine({ marks: [] });
  const places = await slider();
  expect(places.getAttribute('aria-describedby')).toBeNull();
  await userEvent.click(places);
  await userEvent.keyboard('{End}{PageDown}');
  expect(places.getAttribute('aria-valuenow')).toBe('0');
  await userEvent.click(screen.getByRole('button', { name: 'Show as table' }));
  expect(screen.getAllByRole('columnheader')).toHaveLength(3);
});

test('a close axis keeps its line inside the plot when the values never reach 0', async () => {
  drawLine({ close: true, series: [{ id: 'clicks', label: 'Clicks', values: [120, 131, 126, 140, 137] }] });
  const places = await slider();
  const drawing = places.querySelector('svg');
  const height = drawing?.viewBox.baseVal.height ?? 0;
  expect(height).toBeGreaterThan(0);
  const across = [...(drawing?.querySelectorAll('line') ?? [])].filter((line) => line.y1.baseVal.value === line.y2.baseVal.value);
  expect(across.length).toBeGreaterThan(0);
  for (const line of across) expect(line.y1.baseVal.value).toBeLessThanOrEqual(height);
});

test('the table says what the chart says, with a dash for the missing day', async () => {
  drawLine();
  await userEvent.click(screen.getByRole('button', { name: 'Show as table' }));
  const table = screen.getByRole('table', { name: 'Clicks' });
  const rows = [...table.querySelectorAll('tbody tr')].map((row) => row.textContent);
  expect(rows).toEqual(['Dec 1, 20261210', 'Dec 2, 2026—11', 'Dec 3, 2026012', 'Dec 4, 20263013', 'Dec 5, 20264114']);
  expect(screen.queryByRole('slider')).toBeNull();
  await userEvent.click(screen.getByRole('button', { name: 'Show as chart' }));
  expect(await slider()).toBeTruthy();
});

test('a series can be hidden from its legend, but never the last one', async () => {
  drawLine();
  await slider();
  const clicksKey = screen.getByRole('button', { name: 'Clicks' });
  const beforeKey = screen.getByRole('button', { name: 'The days before' });
  await userEvent.click(beforeKey);
  expect(beforeKey.getAttribute('aria-pressed')).toBe('false');
  await userEvent.click(clicksKey);
  expect(clicksKey.getAttribute('aria-pressed')).toBe('true');
});

test('the states before there is a chart', () => {
  render(() => (
    <>
      <LineChart title="Loading" days={days} loading series={[]} />
      <LineChart title="Empty" days={days} series={[{ id: 'none', label: 'None', values: days.map(() => null) }]} />
      <LineChart title="Short" days={days} series={[{ id: 'one', label: 'One', values: [null, null, null, null, 5] }]} />
    </>
  ));
  expect(screen.getByRole('status').textContent).toBe('Loading the chart…');
  expect(screen.getByText('Nothing was measured in this period.')).toBeTruthy();
  expect(screen.getByText('Not enough data yet')).toBeTruthy();
  expect(screen.getByText('A trend needs 2 measured points. There is 1 so far.')).toBeTruthy();
});

test('stacked bars tell the total of a day, and a share of it', async () => {
  render(() => (
    <StackedBars
      title="Visits"
      days={days}
      formats={inEnglish}
      share
      series={[
        { id: 'search', label: 'Search', values: [30, null, 10, 20, 0] },
        { id: 'answers', label: 'Answers', values: [10, null, 30, 20, 0] },
      ]}
    />
  ));
  const places = await screen.findByRole('slider', { name: 'Visits' }, { timeout: 10_000 });
  await userEvent.click(places);
  await userEvent.keyboard('{Home}');
  expect(places.getAttribute('aria-valuetext')).toBe('Dec 1, 2026. Answers 25% (10). Search 75% (30). Total: 40');
  await userEvent.keyboard('{ArrowRight}');
  expect(places.getAttribute('aria-valuetext')).toBe('Dec 2, 2026. Answers Not measured. Search Not measured. Total: 0');
});

test('positions stand in their groups, the best at the foot', async () => {
  render(() => (
    <PositionChart
      title="Positions"
      days={days.slice(0, 2)}
      formats={inEnglish}
      counts={[{ top3: 2, top10: 5, top20: 1, top50: 0, top100: 0, notFound: 3 }, null]}
    />
  ));
  const places = await screen.findByRole('slider', { name: 'Positions' }, { timeout: 10_000 });
  expect(places.getAttribute('aria-valuetext')).toContain('Dec 2, 2026. Not found Not measured');
  const legend = [...document.querySelectorAll('ul li')].map((item) => item.textContent);
  expect(legend.slice(0, 2)).toEqual(['Not found', 'Positions 51 to 100']);
  expect(legend).toContain('Positions 1 to 3');
});

test('a ranking puts the largest first and shows the rest on request', async () => {
  const items = ['a', 'b', 'c', 'd'].map((label, index) => ({ id: label, label: `/${label}`, value: index * 10 }));
  render(() => <BarList title="Pages" items={items} limit={2} formats={inEnglish} />);
  const names = () => [...document.querySelectorAll('ol li')].map((item) => item.firstChild?.textContent);
  expect(names()).toEqual(['/d', '/c']);
  await userEvent.click(screen.getByRole('button', { name: 'Show all 4' }));
  expect(names()).toEqual(['/d', '/c', '/b', '/a']);
});

test('a share bar names each part with its amount and share', () => {
  render(() => (
    <ShareBar
      title="Answers"
      formats={inEnglish}
      parts={[
        { id: 'you', label: 'example.com', value: 3 },
        { id: 'rest', label: 'Everybody else', value: 1, rest: true },
      ]}
    />
  ));
  const parts = [...document.querySelectorAll('ul li')].map((item) => item.textContent);
  expect(parts).toEqual(['example.com375%', 'Everybody else125%']);
});

test('a tile names the period it compares with, and which way is good', () => {
  render(() => (
    <>
      <StatTile label="Clicks" value={224} before={200} against="the 7 days before" formats={inEnglish} />
      <StatTile label="Position" value={6.1} before={8.4} against="the 7 days before" change="plain" better="down" formats={inEnglish} />
      <StatTile label="Share" value={0.3} before={0.3} against="the 7 days before" numbers={shares} change="plain" formats={inEnglish} />
      <StatTile label="Links" value={null} formats={inEnglish} />
      <StatTile label="New" value={4} against="the 7 days before" formats={inEnglish} />
    </>
  ));
  const up = screen.getByText('Up 12% on the 7 days before');
  const down = screen.getByText('Down 2.3 on the 7 days before');
  expect(up.className).toEqual(down.className);
  expect(screen.getByText('Same as the 7 days before')).toBeTruthy();
  expect(screen.getByText('Not measured yet')).toBeTruthy();
  expect(screen.getByText('Nothing to compare with yet')).toBeTruthy();
});

test('a spark line says its first and last value', () => {
  render(() => <SparkLine label="Clicks" values={[null, 4, 9, null]} formats={inEnglish} />);
  expect(screen.getByRole('img', { name: 'Clicks: from 4 to 9' })).toBeTruthy();
});

test('the heat grid is walked by the keyboard and keeps 0 apart from not measured', async () => {
  render(() => (
    <HeatGrid
      title="Clicks by hour"
      rows={['Mon', 'Tue']}
      columns={['00', '01']}
      values={[
        [0, 4],
        [null, 8],
      ]}
      unit="clicks"
      formats={inEnglish}
    />
  ));
  const first = screen.getByRole('gridcell', { name: 'Mon, 00: 0 clicks' });
  expect(first.getAttribute('tabindex')).toBe('0');
  first.focus();
  await userEvent.keyboard('{ArrowDown}');
  expect(document.activeElement?.getAttribute('aria-label')).toBe('Tue, 00: Not measured');
  await userEvent.keyboard('{End}');
  expect(document.activeElement?.getAttribute('aria-label')).toBe('Tue, 01: 8 clicks');
  expect(first.className).not.toEqual(screen.getByRole('gridcell', { name: 'Tue, 00: Not measured' }).className);
});
