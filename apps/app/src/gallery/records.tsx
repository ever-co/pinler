// SPDX-License-Identifier: Apache-2.0
import { RecordCard, RecordCards, RecordHead, type RecordProps, RecordRow, RecordRows, Status } from '@ever-pinler/kit-ui';
import { For } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

const open = (label: string) => () => <button type="button">{label}</button>;

/** The six kinds of record with made-up data, each with facts from other parts beside it. */
const full: readonly (() => RecordProps)[] = [
  () => ({
    kind: 'person',
    name: 'Ines Duarte',
    href: '/kit/records#ines',
    about: 'Halden Clinics · ines.duarte@halden.example',
    always: { maySend: 'Subscribed to Product news', origin: 'Sign-up form on /blog, 4 December' },
    facts: [
      { label: 'Last heard', value: 'Yesterday', from: 'Inbox' },
      { label: 'Score', value: '82 of 100', from: 'People' },
    ],
    action: open('Answer')(),
  }),
  () => ({
    kind: 'company',
    name: 'Halden Clinics',
    href: '/kit/records#halden',
    about: 'halden.example · 3 people known',
    facts: [
      { label: 'Size', value: '200 to 500', from: 'Their site, 2 December' },
      { label: 'Uses now', value: 'A spreadsheet', from: 'Ines Duarte, 8 December' },
    ],
    action: open('See the people')(),
  }),
  () => ({
    kind: 'message',
    name: 'Three things that changed since December',
    href: '/kit/records#three-things',
    about: 'To 214 people',
    always: { approval: 'Not approved' },
    state: <Status status="queued" label="Draft" />,
    facts: [
      { label: 'Goes out', value: 'Tomorrow at 09:00', from: 'Campaign' },
      { label: 'Left out', value: '17 people', from: 'People' },
    ],
    action: open('Read and approve')(),
  }),
  () => ({
    kind: 'campaign',
    name: 'Winter trials',
    href: '/kit/records#winter-trials',
    about: 'Step 5 of 7, sending',
    always: { goal: 'Goal: 40 trials by 31 January' },
    state: <Status status="running" label="Sending" />,
    facts: [
      { label: 'Next', value: 'E-mail 2, tomorrow', from: 'Campaign' },
      { label: 'Trials', value: '9 of 214 people', from: 'Results' },
    ],
    action: open('Pause')(),
  }),
  () => ({
    kind: 'source',
    name: 'reviews.example',
    href: '/kit/records#reviews',
    about: 'Ten tools for a small clinic',
    always: { read: 'Read by the site reader on 12 December' },
    facts: [{ label: 'Taken from it', value: '4 facts', from: 'Mentions' }],
    action: open('See what was read')(),
  }),
  () => ({
    kind: 'result',
    name: 'Trials started',
    href: '/kit/records#trials',
    always: { value: '12', base: 'of 214 people who got the e-mail' },
    facts: [{ label: 'The campaign before', value: '7 of 190', from: 'Results' }],
    action: open('See the 12')(),
  }),
];

const long = 'Bundesverband der niedergelassenen Kieferorthopädinnen und Kieferorthopäden in Schleswig-Holstein und Hamburg';

/** The same kinds with names that do not fit, with nothing in the places and nothing to do. */
const bare: readonly (() => RecordProps)[] = [
  () => ({
    kind: 'person',
    name: 'Maximiliane-Friederike von und zu Hohenstein-Wartenberg-Lichtenau',
    about: `${long} · maximiliane-friederike.von-und-zu-hohenstein-wartenberg-lichtenau@hohenstein-wartenberg.example`,
    always: { maySend: 'Do not write', origin: 'Added by hand by Mara Lindt, 2 December' },
  }),
  () => ({ kind: 'company', name: long }),
  () => ({
    kind: 'message',
    name: 'Re: Re: Fwd: Question about the invoice of November, the second reminder and the address on both of them',
    always: { approval: 'Approved by Mara Lindt, 3 December at 10:32' },
    state: <Status status="failed" label="Did not arrive" />,
  }),
  () => ({
    kind: 'campaign',
    name: 'Everybody who asked for a price in the autumn and has not heard from us since the first of November',
    always: { goal: 'No goal yet' },
  }),
  () => ({
    kind: 'source',
    name: 'the-longest-name-of-a-site-that-anybody-has-ever-registered-and-kept.example',
    always: { read: 'Read by hand on 28 November' },
  }),
  () => ({ kind: 'result', name: 'Clicks on the second link of the last e-mail', always: { value: null, base: 'of 214 people who got the e-mail' } }),
];

const views = [
  { name: 'With facts of other parts', id: 'full', records: full },
  { name: 'With long names and nothing beside them', id: 'bare', records: bare },
] as const;

/** Row, card and head of the six kinds of record. */
export default function Records() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <h1>Records</h1>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/records" />
        <For each={views}>
          {(view) => (
            <>
              <Specimen name={`Rows: ${view.name.toLowerCase()}`} classes="RecordRows, RecordRow">
                <RecordRows label={`Rows, ${view.id}`}>
                  <For each={view.records}>{(record) => <RecordRow {...record()} />}</For>
                </RecordRows>
              </Specimen>
              <Specimen name={`Cards: ${view.name.toLowerCase()}`} classes="RecordCards, RecordCard">
                <RecordCards label={`Cards, ${view.id}`}>
                  <For each={view.records}>{(record) => <RecordCard {...record()} />}</For>
                </RecordCards>
              </Specimen>
              <Specimen name={`Heads: ${view.name.toLowerCase()}`} classes="RecordHead">
                <For each={view.records}>{(record) => <RecordHead {...record()} />}</For>
              </Specimen>
            </>
          )}
        </For>
      </div>
    </main>
  );
}
