// SPDX-License-Identifier: Apache-2.0
import { type Column, DataTable, type Preset, type View } from '@ever-pinler/kit-table';
import { Status } from '@ever-pinler/kit-ui';
import { createSignal } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

interface Keyword {
  id: string;
  phrase: string;
  position: number | null;
  change: number | null;
  volume: number;
  page: string;
  intent: string;
  state: string;
}

const intents = ['Learn', 'Compare', 'Buy', 'Find a place'];
const topics = ['local seo', 'rank tracker', 'answer engine', 'schema markup', 'backlink audit', 'site speed', 'keyword gap'];
const ends = ['for small shops', 'checklist', 'tool', 'pricing', 'near me', 'guide', '2027', 'free', 'examples', 'how to'];

/** The same made-up keywords of example.com on every load. */
function keywords(count: number): Keyword[] {
  return Array.from({ length: count }, (_none, index) => {
    const topic = topics[index % topics.length] ?? '';
    const end = ends[Math.floor(index / topics.length) % ends.length] ?? '';
    const round = Math.floor(index / (topics.length * ends.length));
    const position = index % 11 === 0 ? null : ((index * 37) % 100) + 1;
    return {
      id: String(index),
      phrase: round === 0 ? `${topic} ${end}` : `${topic} ${end} ${round + 1}`,
      position,
      change: position === null ? null : ((index * 13) % 9) - 4,
      volume: ((index * 7919) % 9900) + 10,
      page: `/guides/${topic.replaceAll(' ', '-')}`,
      intent: intents[index % intents.length] ?? '',
      state: position === null ? 'Not found' : 'Found',
    };
  });
}

const columns: Column<Keyword>[] = [
  { id: 'phrase', label: 'Keyword', value: (row) => row.phrase, always: true, filterable: true },
  { id: 'position', label: 'Position', value: (row) => row.position, kind: 'number', filterable: true },
  { id: 'change', label: 'Change', value: (row) => row.change, kind: 'number' },
  { id: 'volume', label: 'Searches a month', value: (row) => row.volume, kind: 'number', filterable: true },
  { id: 'intent', label: 'Intent', value: (row) => row.intent, kind: 'choice', filterable: true },
  {
    id: 'state',
    label: 'State',
    value: (row) => row.state,
    kind: 'choice',
    filterable: true,
    cell: (row) => <Status status={row.state === 'Found' ? 'completed' : 'failed'} label={row.state} />,
  },
  { id: 'page', label: 'Page', value: (row) => row.page, hidden: true },
];

const firstPage: Preset = {
  id: 'first-page',
  name: 'On the first page',
  view: { columns: ['phrase', 'position', 'volume'], sort: { column: 'position', direction: 'ascending' }, filters: [{ column: 'position', kind: 'range', to: 10 }] },
};

function LongTable() {
  const rows = keywords(10_000);
  const [saved, setSaved] = createSignal<Preset[]>([]);
  const [done, setDone] = createSignal('');
  const save = (name: string, view: View) => setSaved((before) => [...before, { id: `saved-${before.length}`, name, view, saved: true }]);
  return (
    <Specimen name="Ten thousand rows" classes="DataTable: columns, sort, filters, views, selection, copy, CSV, cards at phone width">
      <DataTable
        label="Keywords of example.com"
        fileName="keywords"
        rows={rows}
        columns={columns}
        rowId={(row) => row.id}
        presets={[firstPage, ...saved()]}
        onSavePreset={save}
        onRemovePreset={(id) => setSaved((before) => before.filter((preset) => preset.id !== id))}
        selectable
        bulkActions={[{ id: 'track', label: 'Track daily', run: (chosen) => setDone(`${chosen.length} keywords would be tracked daily.`) }]}
      />
      <p class="muted" role="status">
        {done()}
      </p>
    </Specimen>
  );
}

function PagedTable() {
  const all = keywords(237);
  const limit = 50;
  const [offset, setOffset] = createSignal(0);
  const [reading, setReading] = createSignal(false);
  function turn(next: number) {
    setReading(true);
    setTimeout(() => {
      setOffset(next);
      setReading(false);
    }, 300);
  }
  return (
    <Specimen name="Pages of the API" classes="DataTable paging: limit and offset, with the whole count">
      <DataTable
        label="Keywords, page by page"
        rows={all.slice(offset(), offset() + limit)}
        columns={columns}
        rowId={(row) => row.id}
        paging={{ offset: offset(), limit, total: all.length, reading: reading(), onOffset: turn }}
        allRows={() => Promise.resolve(all)}
      />
    </Specimen>
  );
}

function EmptyTables() {
  return (
    <Specimen name="Without rows" classes="empty, loading">
      <DataTable label="No keywords yet" rows={[]} columns={columns} rowId={(row) => row.id} empty="No keywords are tracked yet." />
      <DataTable label="Keywords while they load" rows={[]} columns={columns} rowId={(row) => row.id} loading />
    </Specimen>
  );
}

export default function TableGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <KitGroups current="/kit/table" />
      <h1>Table</h1>
      <p class="muted">Made-up keywords of example.com.</p>
      <LongTable />
      <PagedTable />
      <EmptyTables />
    </main>
  );
}
