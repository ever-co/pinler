// SPDX-License-Identifier: Apache-2.0
import { CopyButton, createElementWidth, downloadFile, kitTexts, type NativeChoice, NativeSelect, toCsv, toTabs } from '@ever-pinler/kit-ui';
import { type Formats, inBrowserLanguage } from '@ever-pinler/runtime-strings';
import type { JSX } from '@solidjs/web';
import { createEffect, createMemo, createSignal, createUniqueId, For, Show, untrack } from 'solid-js';
import { ActionRun, type ActionRunProps } from './action-run.tsx';
import { ColumnControl, FilterChips, FilterControl, ViewControl } from './controls.tsx';
import {
  cellText,
  type Column,
  filterRows,
  nextSort,
  type Preset,
  servedView,
  shownColumns,
  sortRows,
  standardView,
  type View,
} from './model.ts';
import { type Chosen, createSelection } from './selection.ts';
import styles from './table.module.css';
import { windowOf } from './window.ts';

const { text } = kitTexts;

/** How the API pages a list: `limit` rows from `offset`, with the whole count or only whether more follow. */
export interface Paging {
  offset: number;
  limit: number;
  total?: number;
  hasMore?: boolean;
  /** The next page is being read. */
  reading?: boolean;
  onOffset: (offset: number) => void;
}

/** A list the server filters, sorts and counts as a whole. `rows` is the page of it that the view asks for. */
export interface ServedList extends Paging {
  total: number;
  /** The total is an estimate of the server. */
  isAbout?: boolean;
  /** The count in the words of the screen: "41,208 people, 38,914 with an address". */
  words?: string;
  /** Has the server make the file of every row that matches. It works on while the person goes on. */
  onExport?: (view: View) => void;
}

/** What is chosen when an action begins, and how to let go of it. */
export interface Selection {
  chosen: Chosen;
  clear: () => void;
}

export interface BulkAction<Row> {
  id: string;
  label: string;
  /** `rows` are the chosen ones among those the table holds. A list the server keeps has more, and `selection` names them. */
  run: (rows: readonly Row[], selection: Selection) => void;
}

export interface DataTableProps<Row> {
  /** The name of the table, for screen readers and for the file of an export. */
  label: string;
  rows: readonly Row[];
  columns: readonly Column<Row>[];
  rowId: (row: Row) => string;
  /** The view in use. Without it the table keeps its own. */
  view?: View;
  onView?: (view: View) => void;
  /** Views that come with the screen, and those a person saved. Saving and removing are the screen's to keep. */
  presets?: readonly Preset[];
  onSavePreset?: (name: string, view: View) => void;
  onRemovePreset?: (id: string) => void;
  selectable?: boolean;
  bulkActions?: readonly BulkAction<Row>[];
  /** One page of a longer list. Sorting and filters then apply to the rows of the page. */
  paging?: Paging;
  /** The server filters, sorts and counts the list. It takes the place of `paging`. */
  served?: ServedList;
  /** The action on many that is asked, that runs or that has ended. It stands above the rows in place of the buttons. */
  action?: ActionRunProps;
  /** Reads every row of a paged list for the export. */
  allRows?: () => Promise<readonly Row[]>;
  fileName?: string;
  loading?: boolean;
  /** What stands there when there are no rows at all. */
  empty?: string;
  formats?: Formats;
}

/** Room of the scrolled part of a long table; the head stays above it. */
const scrollHeight = 640;
const cardsBelow = 600;
const cardStep = 50;

/**
 * One table for every list of the app: the columns a person picks, sorting, filters with saved views, selection with
 * actions on many rows, copy, export, the pages of the API, and cards at phone width. Thousands of rows scroll
 * smoothly because only the rows in sight are drawn.
 */
export function DataTable<Row>(props: DataTableProps<Row>) {
  const firstView = () => (props.served ? servedView(props.columns) : standardView(props.columns));
  const [ownView, setOwnView] = createSignal<View>(untrack(firstView));
  const view = () => props.view ?? ownView();
  function setView(next: View) {
    setOwnView(next);
    props.onView?.(next);
  }
  const formats = () => props.formats ?? inBrowserLanguage;
  const paging = () => props.served ?? props.paging;
  const captionId = createUniqueId();
  const columns = createMemo(() => shownColumns(props.columns, view()));
  const filtered = createMemo(() => (props.served ? props.rows : filterRows(props.rows, props.columns, view().filters)));
  const ordered = createMemo(() => (props.served ? props.rows : sortRows(filtered(), props.columns, view().sort)));

  const [measure, width] = createElementWidth();
  const isCards = () => width() > 0 && width() < cardsBelow;
  const [cardCount, setCardCount] = createSignal(cardStep);
  const [scrolled, setScrolled] = createSignal(0);
  const shown = createMemo(() => {
    const count = ordered().length;
    if (isCards()) return { first: 0, end: Math.min(count, cardCount()), above: 0, below: 0 };
    return windowOf(count, scrolled(), scrollHeight);
  });
  const drawn = createMemo(() => ordered().slice(shown().first, shown().end));
  let scroller: HTMLDivElement | undefined;
  // Other filters or another order make other rows: they are read from the top.
  createEffect(
    () => [view().filters, view().sort] as const,
    () => {
      if (scroller) scroller.scrollTop = 0;
      setScrolled(0);
      setCardCount(cardStep);
    },
  );

  const shownIds = createMemo(() => ordered().map(props.rowId));
  const selection = createSelection(shownIds);
  const isSelected = (row: Row) => selection.has(props.rowId(row));
  const selectedRows = () => props.rows.filter(isSelected);
  const matching = () => props.served?.total ?? 0;
  /** What a person chose of a list the server keeps belongs to its filters: other filters make another list. */
  createEffect(
    () => (props.served ? JSON.stringify(view().filters) : undefined),
    (filters, before) => {
      if (before !== undefined && filters !== before) selection.clear();
    },
  );
  const chosen = (): Chosen =>
    selection.isEverything()
      ? { kind: 'matching', filters: view().filters, total: matching() }
      : { kind: 'rows', ids: [...selection.picked()] };
  let wasPressed = false;
  function begin(action: BulkAction<Row>) {
    wasPressed = true;
    action.run(selectedRows(), { chosen: chosen(), clear: selection.clear });
  }
  const boxName = () => (props.served ? text('selectPage') : text('selectAll'));

  const rowName = (row: Row) => {
    const first = columns()[0];
    return first ? cellText(first, row, formats()) : props.rowId(row);
  };
  const tableRows = (rows: readonly Row[]) => [
    columns().map(({ label }) => label),
    ...rows.map((row) => columns().map((column) => column.value(row))),
  ];
  const copied = () => toTabs(tableRows(selectedRows().length > 0 ? selectedRows() : ordered()));
  const [exporting, setExporting] = createSignal(false);
  async function exportCsv() {
    if (props.served?.onExport) return props.served.onExport(view());
    setExporting(true);
    try {
      const every = props.allRows ? await props.allRows() : props.rows;
      const rows = sortRows(filterRows(every, props.columns, view().filters), props.columns, view().sort);
      downloadFile(`${props.fileName ?? props.label}.csv`, toCsv(tableRows(rows)), 'text/csv;charset=utf-8');
    } finally {
      setExporting(false);
    }
  }

  const sortChoices = (): NativeChoice[] => [
    { value: '', label: text('asListed') },
    ...props.columns.filter(({ sortable }) => sortable !== false).map((column) => ({ value: column.id, label: column.label })),
  ];
  function sortBy(id: string) {
    const column = props.columns.find((one) => one.id === id);
    setView({ ...view(), sort: column ? nextSort(column, undefined) : undefined });
  }
  const columnCount = () => columns().length + (props.selectable ? 1 : 0);
  /** A list the server keeps has more rows than stand here. Without a way to read them all there is no file of it. */
  const canExport = () => !props.served || props.served.onExport !== undefined || props.allRows !== undefined;
  const firstPlace = () => (props.served?.offset ?? 0) + shown().first + 2;

  return (
    <div ref={measure} class={[styles.frame, isCards() ? styles.cards : undefined]}>
      <Show when={props.served}>{(served) => <Count served={served()} formats={formats()} />}</Show>
      <div class={styles.toolbar}>
        <div class={styles.controls}>
          <FilterControl
            columns={props.columns}
            rows={props.rows}
            view={view()}
            onView={setView}
            formats={formats()}
            asksServer={props.served !== undefined}
          />
          <ColumnControl columns={props.columns} rows={props.rows} view={view()} onView={setView} formats={formats()} />
          <ViewControl
            view={view()}
            standard={firstView()}
            presets={props.presets ?? []}
            onView={setView}
            onSave={props.onSavePreset}
            onRemove={props.onRemovePreset}
          />
          <Show when={isCards()}>
            <label class={styles.sortField}>
              {text('sortBy')}
              <NativeSelect value={view().sort?.column ?? ''} choices={sortChoices()} onPick={sortBy} />
            </label>
          </Show>
        </div>
        <div class={styles.controls}>
          <CopyButton label={text('copyRows')} text={copied()} />
          <Show when={canExport()}>
            <button type="button" class="text-button" disabled={exporting()} onClick={exportCsv}>
              {exporting() ? text('exporting') : text('exportCsv')}
            </button>
          </Show>
        </div>
      </div>
      <FilterChips columns={props.columns} rows={props.rows} view={view()} onView={setView} formats={formats()} />
      <Show
        when={props.action}
        fallback={
          <Show when={selection.isEverything() || selection.picked().size > 0}>
            <SelectionBar
              count={selection.picked().size}
              matching={matching()}
              isAbout={props.served?.isAbout}
              isEverything={selection.isEverything()}
              canTakeEverything={selection.state() === 'all' && matching() > ordered().length}
              formats={formats()}
              onTakeEverything={selection.takeEverything}
              onClear={selection.clear}
            >
              <For each={props.bulkActions ?? []}>
                {(action) => (
                  <button type="button" onClick={() => begin(action)}>
                    {action.label}
                  </button>
                )}
              </For>
            </SelectionBar>
          </Show>
        }
      >
        {(action) => <ActionRun {...action()} wasPressed={wasPressed} />}
      </Show>
      <Show when={isCards() && props.served && props.selectable && drawn().length > 0}>
        <label class={styles.pickPage}>
          <PageBox state={selection.state()} onPick={selection.pickShown} />
          {boxName()}
        </label>
      </Show>
      <div
        ref={(element) => {
          scroller = element;
        }}
        class={[styles.scroll, paging()?.reading ? styles.reading : undefined]}
        tabindex="0"
        role="region"
        aria-labelledby={captionId}
        aria-busy={paging()?.reading || props.loading ? 'true' : 'false'}
        onScroll={(event) => setScrolled(event.currentTarget.scrollTop)}
      >
        <table aria-rowcount={(props.served?.total ?? ordered().length) + 1} class={props.selectable ? styles.withSelection : undefined}>
          <caption id={captionId} class={styles.hidden}>
            {props.label}
          </caption>
          <thead>
            <tr aria-rowindex="1">
              <Show when={props.selectable}>
                <th scope="col" class={styles.select}>
                  <PageBox name={boxName()} isEmpty={drawn().length === 0} state={selection.state()} onPick={selection.pickShown} />
                </th>
              </Show>
              <For each={columns()}>
                {(column) => (
                  <HeadCell column={column} sort={view().sort} onSort={() => setView({ ...view(), sort: nextSort(column, view().sort) })} />
                )}
              </For>
            </tr>
          </thead>
          <tbody>
            <Show when={shown().above > 0}>
              <Spacer height={shown().above} columns={columnCount()} />
            </Show>
            <Show when={props.loading && drawn().length === 0}>
              <For each={boneRows}>
                {() => (
                  <tr class={styles.boneRow} aria-hidden="true">
                    <Show when={props.selectable}>
                      <td class={styles.select} />
                    </Show>
                    <For each={columns()}>
                      {() => (
                        <td>
                          <span class={styles.bone} />
                        </td>
                      )}
                    </For>
                  </tr>
                )}
              </For>
            </Show>
            <For each={drawn()}>
              {(row, index) => (
                <tr aria-rowindex={firstPlace() + index()} aria-selected={props.selectable ? (isSelected(row) ? 'true' : 'false') : undefined}>
                  <Show when={props.selectable}>
                    <td class={styles.select}>
                      <input
                        type="checkbox"
                        aria-label={text('selectRow', { name: rowName(row) })}
                        checked={isSelected(row)}
                        onClick={(event) => selection.pick(shown().first + index(), event.currentTarget.checked, event.shiftKey)}
                      />
                    </td>
                  </Show>
                  <For each={columns()}>{(column, place) => <Cell column={column} row={row} isName={place() === 0} formats={formats()} />}</For>
                </tr>
              )}
            </For>
            <Show when={shown().below > 0}>
              <Spacer height={shown().below} columns={columnCount()} />
            </Show>
          </tbody>
        </table>
        <Nothing {...props} filtered={filtered().length} isFiltered={view().filters.length > 0} onClear={() => setView({ ...view(), filters: [] })} />
      </div>
      <Footer {...props} paging={paging()} count={ordered().length} shown={shown().end} isCards={isCards()} onMore={() => setCardCount((count) => count + cardStep)} />
    </div>
  );
}

interface PageBoxProps {
  /** Without a name it stands in its own label. */
  name?: string;
  /** No row is there to pick, because the rows are still on their way or because there are none. */
  isEmpty?: boolean;
  state: 'none' | 'some' | 'all';
  onPick: (isTicked: boolean) => void;
}

/** Picks every row in sight. */
function PageBox(props: PageBoxProps) {
  let box: HTMLInputElement | undefined;
  createEffect(
    () => props.state,
    (state) => {
      if (box) box.indeterminate = state === 'some';
    },
  );
  return (
    <input
      ref={(element) => {
        box = element;
      }}
      type="checkbox"
      aria-label={props.name}
      disabled={props.isEmpty}
      checked={props.state === 'all'}
      onChange={(event) => props.onPick(event.currentTarget.checked)}
    />
  );
}

/** How long the list is, before anything of it. A new count is read out, so a person hears what a filter did. */
function Count(props: { served: ServedList; formats: Formats }) {
  const words = () => {
    if (props.served.words) return props.served.words;
    const values = { count: props.served.total, number: props.formats.number(props.served.total) };
    return props.served.isAbout ? text('aboutRows', values) : text('allRows', values);
  };
  return (
    <p class={styles.count} role="status">
      {words()}
    </p>
  );
}

interface SelectionBarProps {
  count: number;
  matching: number;
  isAbout?: boolean;
  isEverything: boolean;
  /** The whole page is chosen, and the list goes on after it. */
  canTakeEverything: boolean;
  formats: Formats;
  onTakeEverything: () => void;
  onClear: () => void;
  children: JSX.Element;
}

/** What is chosen, in words, with what can be done with it. */
function SelectionBar(props: SelectionBarProps) {
  const matching = () => ({ count: props.formats.number(props.matching) });
  const words = () => {
    if (!props.isEverything) return text('selectedRows', { count: props.count });
    return props.isAbout ? text('selectedAbout', matching()) : text('selectedMatching', matching());
  };
  return (
    <div class={styles.bulk} role="region" aria-label={words()}>
      <strong>{words()}</strong>
      <Show when={props.canTakeEverything && !props.isEverything}>
        <button type="button" class="text-button" onClick={() => props.onTakeEverything()}>
          {props.isAbout ? text('selectAbout', matching()) : text('selectMatching', matching())}
        </button>
      </Show>
      {props.children}
      <button type="button" class="text-button" onClick={() => props.onClear()}>
        {text('clearSelection')}
      </button>
    </div>
  );
}

/** The rows drawn while the first rows are read: grey bars where the cells will stand. */
const boneRows = [1, 2, 3, 4, 5];

function HeadCell<Row>(props: { column: Column<Row>; sort: View['sort']; onSort: () => void }) {
  const direction = () => (props.sort?.column === props.column.id ? props.sort.direction : undefined);
  const isNumber = () => props.column.kind === 'number';
  return (
    <th scope="col" class={isNumber() ? styles.number : undefined} aria-sort={direction() ?? 'none'}>
      <Show when={props.column.sortable !== false} fallback={props.column.label}>
        <button type="button" class={styles.sort} onClick={() => props.onSort()}>
          {props.column.label}
          <SortArrow direction={direction()} />
        </button>
      </Show>
    </th>
  );
}

const arrows = { ascending: 'M5 2 9 8H1z', descending: 'M5 8 9 2H1z', none: 'M5 1 8 4.5H2zM5 9 2 5.5h6z' } as const;

/** Which way a column is sorted, or two faint arrows when it can be. */
function SortArrow(props: { direction: 'ascending' | 'descending' | undefined }) {
  return (
    <svg viewBox="0 0 10 10" aria-hidden="true" class={[styles.arrow, props.direction ? styles.sorted : undefined]}>
      <path d={arrows[props.direction ?? 'none']} />
    </svg>
  );
}

function Cell<Row>(props: { column: Column<Row>; row: Row; isName: boolean; formats: Formats }) {
  const words = () => cellText(props.column, props.row, props.formats);
  // An empty cell says so with a dash, which the copy and the export leave out.
  const content = (): JSX.Element => props.column.cell?.(props.row) ?? (words() === '' ? <span class={styles.empty}>—</span> : words());
  const isNumber = () => props.column.kind === 'number';
  return (
    <Show
      when={props.isName}
      fallback={
        <td class={isNumber() ? styles.number : undefined} data-label={props.column.label}>
          {content()}
        </td>
      }
    >
      <th scope="row" class={styles.name}>
        {content()}
      </th>
    </Show>
  );
}

/** The room of rows that are not drawn. The drawing has the height of the rows and no width to speak of. */
function Spacer(props: { height: number; columns: number }) {
  return (
    <tr class={styles.spacer} aria-hidden="true">
      <td colspan={props.columns}>
        <svg viewBox={`0 0 1 ${props.height}`} />
      </td>
    </tr>
  );
}

function Nothing<Row>(props: DataTableProps<Row> & { filtered: number; isFiltered: boolean; onClear: () => void }) {
  const hidesRows = () => props.rows.length > 0 || (props.served !== undefined && props.isFiltered);
  return (
    <Show when={!props.loading && props.filtered === 0}>
      <div class={styles.nothing}>
        <Show when={hidesRows()} fallback={<p>{props.empty ?? text('noRows')}</p>}>
          <p>{text('noMatch')}</p>
          <button type="button" class="text-button" onClick={() => props.onClear()}>
            {text('clearFilters')}
          </button>
        </Show>
      </div>
    </Show>
  );
}

function Footer<Row>(props: DataTableProps<Row> & { count: number; shown: number; isCards: boolean; onMore: () => void }) {
  const formats = () => props.formats ?? inBrowserLanguage;
  const number = (value: number) => formats().number(value);
  const pageWords = (paging: Paging) => {
    const first = number(paging.offset + 1);
    const last = number(paging.offset + props.rows.length);
    if (paging.total === undefined) return text('rowsFrom', { first, last });
    const total = number(paging.total);
    return props.served?.isAbout ? text('rowsOfAbout', { first, last, total }) : text('rowsOf', { first, last, total });
  };
  const hasNext = (paging: Paging) => {
    if (paging.hasMore !== undefined) return paging.hasMore;
    return paging.total !== undefined && paging.offset + paging.limit < paging.total;
  };
  const left = () => Math.min(cardStep, props.count - props.shown);
  return (
    <div class={styles.footer}>
      <Show when={props.loading}>
        <span role="status">{text('readingRows')}</span>
      </Show>
      <Show when={props.isCards && left() > 0}>
        <button type="button" onClick={() => props.onMore()}>
          {text('showMore', { count: number(left()) })}
        </button>
      </Show>
      <Show when={props.paging}>
        {(paging) => (
          <Show when={props.rows.length > 0}>
            <span class={styles.pages}>{pageWords(paging())}</span>
            <div class={styles.controls}>
              <button
                type="button"
                disabled={paging().offset === 0 || paging().reading}
                onClick={() => paging().onOffset(Math.max(0, paging().offset - paging().limit))}
              >
                {text('previous')}
              </button>
              <button type="button" disabled={!hasNext(paging()) || paging().reading} onClick={() => paging().onOffset(paging().offset + paging().limit)}>
                {text('next')}
              </button>
            </div>
          </Show>
        )}
      </Show>
    </div>
  );
}
