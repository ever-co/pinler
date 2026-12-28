// SPDX-License-Identifier: Apache-2.0
// The settings above a table: its filters, its columns and its saved views. Each is a small layer beside its button.
import { Icon, kitTexts, Popover } from '@ever-pinler/kit-ui';
import type { Formats } from '@ever-pinler/runtime-strings';
import { createSignal, For, Match, onCleanup, Show, Switch } from 'solid-js';
import {
  choicesOf,
  type Column,
  type Filter,
  type Preset,
  sameView,
  type View,
  withColumn,
  withFilter,
  withoutFilter,
} from './model.ts';
import styles from './table.module.css';

const { text } = kitTexts;

interface ControlProps<Row> {
  columns: readonly Column<Row>[];
  rows: readonly Row[];
  view: View;
  onView: (view: View) => void;
  formats: Formats;
  /** Every change of a filter is a question to the server, so a text is asked when the typing pauses. */
  asksServer?: boolean;
}

const typingPause = 300;

const filterOf = (view: View, column: string) => view.filters.find((filter) => filter.column === column);

function readNumber(field: string): number | undefined {
  if (field.trim() === '') return undefined;
  const number = Number(field);
  return Number.isFinite(number) ? number : undefined;
}

/** Escape closes the layer while the field still has the focus. Safari then never tells that the field changed. */
function onEscape(keep: (field: string) => void) {
  return (event: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
    if (event.key === 'Escape') keep(event.currentTarget.value);
  };
}

function RangeFilter<Row>(props: ControlProps<Row> & { column: Column<Row> }) {
  const current = () => {
    const filter = filterOf(props.view, props.column.id);
    return filter?.kind === 'range' ? filter : undefined;
  };
  const set = (bound: 'from' | 'to', field: string) => {
    const number = readNumber(field);
    if (number === current()?.[bound]) return;
    const filter: Filter = { column: props.column.id, kind: 'range', from: current()?.from, to: current()?.to, [bound]: number };
    props.onView(withFilter(props.view, filter));
  };
  return (
    <div class={styles.range}>
      <label>
        {text('atLeast')}
        <input
          type="number"
          inputmode="decimal"
          value={current()?.from ?? ''}
          onChange={(event) => set('from', event.currentTarget.value)}
          onKeyDown={onEscape((field) => set('from', field))}
        />
      </label>
      <label>
        {text('atMost')}
        <input
          type="number"
          inputmode="decimal"
          value={current()?.to ?? ''}
          onChange={(event) => set('to', event.currentTarget.value)}
          onKeyDown={onEscape((field) => set('to', field))}
        />
      </label>
    </div>
  );
}

function ChoiceFilter<Row>(props: ControlProps<Row> & { column: Column<Row> }) {
  const ticked = () => {
    const filter = filterOf(props.view, props.column.id);
    return filter?.kind === 'oneOf' ? filter.values : [];
  };
  const toggle = (value: string, isTicked: boolean) => {
    const others = ticked().filter((one) => one !== value);
    const values = isTicked ? [...others, value] : others;
    props.onView(withFilter(props.view, { column: props.column.id, kind: 'oneOf', values }));
  };
  return (
    <div class={styles.choices}>
      <For each={choicesOf(props.column, props.rows)}>
        {(value) => (
          <label>
            <input type="checkbox" checked={ticked().includes(value)} onChange={(event) => toggle(value, event.currentTarget.checked)} />
            {value}
          </label>
        )}
      </For>
    </div>
  );
}

function TextFilter<Row>(props: ControlProps<Row> & { column: Column<Row> }) {
  const current = () => {
    const filter = filterOf(props.view, props.column.id);
    return filter?.kind === 'contains' ? filter.text : '';
  };
  let pause: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(pause));
  function ask(words: string) {
    clearTimeout(pause);
    if (words !== current()) props.onView(withFilter(props.view, { column: props.column.id, kind: 'contains', text: words }));
  }
  function type(words: string) {
    if (!props.asksServer) return ask(words);
    clearTimeout(pause);
    pause = setTimeout(() => ask(words), typingPause);
  }
  return (
    <label class={styles.contains}>
      {text('contains')}
      <input
        type="search"
        value={current()}
        onInput={(event) => type(event.currentTarget.value)}
        onChange={(event) => ask(event.currentTarget.value)}
        onKeyDown={onEscape(ask)}
      />
    </label>
  );
}

/** The filters of every column that has one, in one layer. They work as they are typed. */
export function FilterControl<Row>(props: ControlProps<Row>) {
  const filterable = () => props.columns.filter(({ filterable }) => filterable);
  return (
    <Show when={filterable().length > 0}>
      <Popover label={text('filter')} title={text('filterTitle')} count={props.view.filters.length}>
        <For each={filterable()}>
          {(column) => (
            <fieldset class={styles.filter}>
              <legend>{column.label}</legend>
              <Switch>
                <Match when={column.kind === 'number'}>
                  <RangeFilter {...props} column={column} />
                </Match>
                <Match when={column.kind === 'choice'}>
                  <ChoiceFilter {...props} column={column} />
                </Match>
                <Match when={true}>
                  <TextFilter {...props} column={column} />
                </Match>
              </Switch>
            </fieldset>
          )}
        </For>
      </Popover>
    </Show>
  );
}

function filterWords<Row>(filter: Filter, column: Column<Row>, formats: Formats): string {
  if (filter.kind === 'contains') return filter.text;
  if (filter.kind === 'oneOf') return filter.values.join(', ');
  const from = filter.from === undefined ? '' : formats.number(filter.from, column.numbers);
  const to = filter.to === undefined ? '' : formats.number(filter.to, column.numbers);
  if (filter.from === undefined) return text('orLess', { to });
  if (filter.to === undefined) return text('orMore', { from });
  return text('between', { from, to });
}

/** The filters in use, each with its cross, and one button that takes them all away. */
export function FilterChips<Row>(props: ControlProps<Row>) {
  const columnOf = (id: string) => props.columns.find((column) => column.id === id);
  return (
    <Show when={props.view.filters.length > 0}>
      <ul class={styles.chips}>
        <For each={props.view.filters}>
          {(filter) => (
            <Show when={columnOf(filter.column)}>
              {(column) => (
                <li>
                  {text('filtered', { name: column().label, value: filterWords(filter, column(), props.formats) })}
                  <button
                    type="button"
                    aria-label={text('removeFilter', { name: column().label })}
                    onClick={() => props.onView(withoutFilter(props.view, filter.column))}
                  >
                    <Icon name="x" />
                  </button>
                </li>
              )}
            </Show>
          )}
        </For>
        <li>
          <button type="button" class="text-button" onClick={() => props.onView({ ...props.view, filters: [] })}>
            {text('clearFilters')}
          </button>
        </li>
      </ul>
    </Show>
  );
}

/** Which columns stand in the table. The name of a row always stands. */
export function ColumnControl<Row>(props: ControlProps<Row>) {
  const choosable = () => props.columns.filter(({ always }) => !always);
  const hiddenCount = () => choosable().filter(({ id }) => !props.view.columns.includes(id)).length;
  return (
    <Show when={choosable().length > 1}>
      <Popover label={text('columns')} title={text('columnsTitle')} count={hiddenCount()}>
        <div class={styles.choices}>
          <For each={choosable()}>
            {(column) => (
              <label>
                <input
                  type="checkbox"
                  checked={props.view.columns.includes(column.id)}
                  onChange={(event) => props.onView(withColumn(props.view, props.columns, column.id, event.currentTarget.checked))}
                />
                {column.label}
              </label>
            )}
          </For>
        </div>
      </Popover>
    </Show>
  );
}

interface ViewControlProps {
  view: View;
  standard: View;
  presets: readonly Preset[];
  onView: (view: View) => void;
  onSave?: (name: string, view: View) => void;
  onRemove?: (id: string) => void;
}

/** The standard view, the views that come with a screen and those a person saved, and saving the one in use. */
export function ViewControl(props: ViewControlProps) {
  const [name, setName] = createSignal('');
  const all = (): Preset[] => [{ id: 'standard', name: text('standardView'), view: props.standard }, ...props.presets];
  const isCurrent = (preset: Preset) => sameView(preset.view, props.view);
  const isSaved = () => all().some(isCurrent);
  function save(event: SubmitEvent) {
    event.preventDefault();
    const chosen = name().trim();
    if (chosen === '') return;
    props.onSave?.(chosen, props.view);
    setName('');
  }
  return (
    <Show when={props.presets.length > 0 || props.onSave}>
      <Popover label={text('views')} title={text('viewsTitle')}>
        <ul class={styles.presets}>
          <For each={all()}>
            {(preset) => (
              <li>
                <button type="button" aria-pressed={isCurrent(preset) ? 'true' : 'false'} onClick={() => props.onView(preset.view)}>
                  {preset.name}
                </button>
                <Show when={preset.saved && props.onRemove}>
                  {(remove) => (
                    <button type="button" class={styles.remove} aria-label={text('removeView', { name: preset.name })} onClick={() => remove()(preset.id)}>
                      <Icon name="x" />
                    </button>
                  )}
                </Show>
              </li>
            )}
          </For>
        </ul>
        <Show when={props.onSave && !isSaved()}>
          <form class={styles.saveView} onSubmit={save}>
            <label>
              {text('viewName')}
              <input value={name()} maxlength="60" onInput={(event) => setName(event.currentTarget.value)} />
            </label>
            <button type="submit">{text('saveView')}</button>
          </form>
        </Show>
      </Popover>
    </Show>
  );
}
