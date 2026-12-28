# The web kit

The parts every page of the web app is built from live in `packages/kit`. Each one has a page in the gallery of a test
build (`/kit`), drawn with made-up data, so a part is seen and tried before a page uses it.

## Which chart for which question

The charts are `@ever-pinler/kit-charts` (`packages/kit/charts`), the table is `@ever-pinler/kit-table`
(`packages/kit/table`). Their gallery pages are `/kit/charts` and `/kit/table`. A page picks the part by the question a
person asks of it, not by how it looks.

| The question | The part | Notes |
|---|---|---|
| What is the number now, and is it better than before? | `StatTile` | A label, the number and its change against a named period. `better="down"` for positions, where lower is better. A short trend line only where the days matter. Several stand in one row, `class="tiles"`, with a hairline between two. |
| How did it go, day by day? | `LineChart` | Up to four named series in the first hues; more fold into a quiet rest. `area` for one main series, `ranks` for positions (1 at the top), a series with `tone: 'rest'` for the period before. |
| Is it rising or falling, in a small space? | `SparkLine` | Inside a tile or a row; no axis, so never the only place a number is shown. |
| What makes up the total, day by day? | `StackedBars` | Parts of one whole on each day; `share` to compare the parts when totals differ a lot. |
| How many keywords stand in each group of positions? | `PositionChart` | Positions 1 to 3, 4 to 10 and so on to not found, darkest for the best. |
| Which ones are largest? | `BarList` | A ranked list with thin bars and the number beside each; long lists show the first ones and a button for the rest. |
| How is one total shared? | `ShareBar` | One bar of parts with the amounts and shares below; a handful of parts, the rest folded together. |
| When does it happen, by day and hour? | `HeatGrid` | Seven steps of one hue; zero has its own step and a day not measured is hatched. |
| What are the rows, and which of them do I act on? | `DataTable` | Chosen columns, sort, filters with saved views, selection with bulk actions, paging, copy and CSV. Cards at phone width. |

What holds for every chart:

- A day that was not measured is a gap, hatched, and named "Not measured" in the legend and the tooltip. It is never
  drawn as zero. Give the values of every day of the period, with `null` where nothing was measured (`valuesOn` and
  `daysOf` in `data/days.ts` make that list from the rows of the API).
- Days are calendar days in the time zone of the project (`dayIn`, `hourIn`). Name the time zone in the note of the
  chart when it is not the one of the person.
- Colours come from `--chart-*` in `packages/kit/tokens/src/charts.css`, light and dark. A series keeps its colour
  when others are hidden, so give each one a fixed `slot` when the list can change.
- Every chart has a title, a legend when it shows two series or more, a "Show as table" switch, a keyboard way through
  its days (arrows, Home, End) with the same tooltip as the pointer, and the states loading, empty and "not enough data
  yet". `printTable` prints the table under the chart in a report.
- What happened on single days (an e-mail sent, an entry gone live, a note) is `marks` of `LineChart`: small signs in ink
  under the plot, a diamond for a note. Signs that would touch are one with a number. The words of a mark stand in the
  tooltip, in the sentence a screen reader says for the day, and in the last column of the table; page up and page down go
  from one marked day to the next. A mark says what happened on that day, never that it caused the line.
- Numbers are written with the formats of `@ever-pinler/runtime-strings`; pass `formats` only to override the language
  of the browser.
- One main chart on a page is the largest thing on it (`size="large"`); the others are smaller and of another kind.

The overview of a project (`packages/features/overview`) is the example of a measuring page: a band of tiles, one main
line chart against the period before, the positions and the share of answers beside each other, and the portfolio of
every project as one table.

## The menu and the pages of an area

The menu of a project has one entry per area, in the groups of `areaGroups` (`packages/contract/feature/src/positions.ts`).
An area without a page is not there, and an entry leads to the first page of its area. The name of a group folds it, except
for the first group and the one that holds the open page. The browser keeps what a person folded. In a menu with more than
12 entries the group "Tools and set-up" starts folded. Up to 800 px one row stands for the sidebar and the
top bar: the open area, the search and the side panel. The area opens the same menu over the page.

What belongs to no project stands in the menu at the foot of the sidebar: the pages a feature gives as `accountLinks`, Preferences, the source and signing
out. Nothing of it is on a page of a project.

The search (Ctrl K) lists every page the installation has, from the same declarations, so a feature adds nothing for it. A page is found by its name, by
its title and by the old names of its area. One that is off or meant for another role says so and opens all the same. What the operator left out is not
listed.

Single keys work everywhere outside fields, dialogs and the side panel: `g` and a letter opens an area, `j` and `k` move in a list. A list takes part when
its rows call `declareRow` of the kit, which also names what `a` (answer), `e` (close) and `s` (put off) do in the row. An approval gets no key. `?` lists
what works on the open page.

The pages of an area stand in one row of links under the title, the open one underlined, whichever features they come
from. The frame draws it: a feature declares each page as a tab of its area (`navigation` in [modules.md](modules.md)) and
draws no row. An area with one page has none. On a phone the row scrolls on its own and starts at the open page. Rarer pages stand in the menu "More" at its end, and the open one of them stands in
the row. `Tabs` is for parts of one page that have no address of their own: a few small buttons above what they choose,
the chosen one filled, so that a page never shows two underlined rows.
