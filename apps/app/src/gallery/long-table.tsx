// SPDX-License-Identifier: Apache-2.0
import {
  ActionRun,
  type ActionState,
  type AddressValues,
  type Column,
  createAddressView,
  DataTable,
  offsetFromAddress,
  type Selection,
  servedView,
} from '@ever-pinler/kit-table';
import { ErrorMessage, Refusal } from '@ever-pinler/kit-ui';
import { useSearchParams } from '@solidjs/router';
import { createEffect, createSignal, For, onSettled } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';
import { callRun, readPeople, type RunStep } from './people-calls.ts';
import { columns as facts, type PeoplePage, type Person, refusal } from './people.ts';

const limit = 50;
const readEvery = 700;
const number = (value: number) => value.toLocaleString('en-US');

const columns: Column<Person>[] = facts.map((column) => {
  if (column.id !== 'may') return column;
  return { ...column, cell: ({ maySend }) => (maySend === refusal ? <Refusal>{maySend}</Refusal> : maySend) };
});

/** The action as the server has it, read again while it runs. */
function createRun(onError: (cause: unknown) => void) {
  const [state, setState] = createSignal<ActionState | null>(null);
  const [isBusy, setBusy] = createSignal(false);
  async function call(step: RunStep, selection?: Selection) {
    setBusy(step !== 'read');
    try {
      setState(await callRun(step, selection?.chosen));
    } catch (cause) {
      onError(cause);
    } finally {
      setBusy(false);
    }
  }
  // Whoever left the page while the action ran finds it again.
  onSettled(() => void call('read'));
  createEffect(state, (now) => {
    if (now?.kind !== 'working') return;
    const timer = setTimeout(() => void call('read'), readEvery);
    return () => clearTimeout(timer);
  });
  return { state, isBusy, call };
}

function People() {
  const [address, setAddress] = useSearchParams<AddressValues>();
  const [page, setPage] = createSignal<PeoplePage>();
  const [error, setError] = createSignal<unknown>(null);
  const [isReading, setReading] = createSignal(false);
  const run = createRun(setError);
  let selection: Selection | undefined;
  const { view, setView } = createAddressView(columns, address, setAddress);
  createEffect(
    () => ({ filters: view().filters, sort: view().sort, from: offsetFromAddress(address), limit }),
    (question) => {
      const reader = new AbortController();
      setReading(true);
      readPeople(question, reader.signal)
        .then((found) => {
          setPage(found);
          setReading(false);
        })
        .catch((cause: unknown) => {
          if (!reader.signal.aborted) setError(cause);
        });
      return () => reader.abort();
    },
  );
  const words = () => {
    const found = page();
    return found ? `${number(found.total)} people, ${number(found.mayGetMail)} may get mail` : undefined;
  };
  function close() {
    const isDone = run.state()?.kind !== 'asking';
    void run.call('close');
    if (isDone) selection?.clear();
  }
  const action = () => {
    const state = run.state();
    if (!state) return undefined;
    return {
      name: 'Add the tag Trial',
      state,
      isBusy: run.isBusy(),
      onStart: () => void run.call('start'),
      onStop: () => void run.call('stop'),
      onUndo: () => void run.call('undo'),
      onClose: close,
    };
  };
  return (
    <Specimen name="A hundred thousand rows" classes="DataTable served: the count first, filters in the address, a page or all that match, an action as a run">
      <ErrorMessage error={error()} />
      <DataTable
        label="People of example.com"
        rows={page()?.rows ?? []}
        columns={columns}
        rowId={(person) => person.id}
        view={view()}
        onView={setView}
        served={{
          offset: offsetFromAddress(address),
          limit,
          total: page()?.total ?? 0,
          words: words(),
          reading: isReading(),
          onOffset: (from) => setAddress({ from: from === 0 ? undefined : String(from) }),
        }}
        loading={page() === undefined}
        empty="Nobody is here yet."
        selectable
        bulkActions={[
          {
            id: 'tag',
            label: 'Add the tag Trial',
            run: (_rows, chosen) => {
              selection = chosen;
              void run.call('ask', chosen);
            },
          },
        ]}
        action={action()}
      />
    </Specimen>
  );
}

const estimated: readonly Person[] = ['Ines Duarte', 'Tomas Reyl', 'Mara Lind'].map((name, place) => ({
  id: String(place),
  name,
  address: `${name.toLowerCase().replace(' ', '.')}@halden.example`,
  maySend: place === 1 ? refusal : 'Subscribed',
  company: 'Halden Clinics',
  country: 'Portugal',
  role: 'Buyer',
  score: 82 - place * 9,
  heard: '2026-12-18',
  source: 'Sign-up form',
  language: 'Portuguese',
}));

function Estimate() {
  const [view, setView] = createSignal(servedView(columns));
  return (
    <Specimen name="A count that is an estimate" classes="DataTable served: isAbout, a file made by the server">
      <DataTable
        label="People, estimated"
        rows={estimated}
        columns={columns}
        rowId={(person) => person.id}
        view={view()}
        onView={setView}
        served={{ offset: 0, limit: 3, total: 41_200, isAbout: true, onOffset: () => undefined, onExport: () => undefined }}
        selectable
      />
    </Specimen>
  );
}

const states: readonly { name: string; state: ActionState }[] = [
  {
    name: 'Before it begins',
    state: {
      kind: 'asking',
      sentence: '41,102 people get the tag Trial.',
      examples: ['Ines Duarte', 'Tomas Reyl', 'Mara Lind'],
      leftOut: [
        { count: 84, why: 'they have the tag already' },
        { count: 22, why: 'they asked us to keep nothing about them' },
      ],
      start: 'Add the tag to 41,102 people',
    },
  },
  { name: 'While it runs', state: { kind: 'working', done: 12_400, of: 41_102, leftOut: 106, failed: 2 } },
  {
    name: 'Its result',
    state: {
      kind: 'finished',
      done: 41_100,
      leftOut: 106,
      failed: 2,
      refused: [
        { name: 'Rosa Leroy', why: 'was removed while the action ran' },
        { name: 'Emil Haas', why: 'has 50 tags, and a person has at most 50' },
      ],
      undoUntil: '30 December',
    },
  },
  { name: 'Stopped in the middle', state: { kind: 'finished', wasStopped: true, done: 12_400, leftOut: 106, failed: 0, refused: [], undoUntil: '30 December' } },
  { name: 'Taken back', state: { kind: 'undone', count: 41_097, stays: '3 were changed by hand and stay' } },
];

const nothing = () => undefined;

export default function LongTables() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <h1>Long table</h1>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/long-table" />
        <People />
        <Estimate />
        <For each={states}>
          {({ name, state }) => (
            <Specimen name={name} classes="ActionRun">
              <ActionRun name="Add the tag Trial" state={state} onStart={nothing} onStop={nothing} onUndo={nothing} onClose={nothing} />
            </Specimen>
          )}
        </For>
      </div>
    </main>
  );
}
