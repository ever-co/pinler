// SPDX-License-Identifier: Apache-2.0
// A hundred thousand made-up people for the long table of the kit, counted, filtered and sorted as a server does it,
// and one action on many of them that runs while the page asks how far it is.
import type { ActionState, Chosen } from '@ever-pinler/kit-table';
import { filterRows, sortRows } from '@ever-pinler/kit-table/model';
import type { PeopleQuestion } from '../../src/gallery/people-calls.ts';
import { columns, consents, countries, languages, type PeoplePage, type Person, refusal, roles, sources } from '../../src/gallery/people.ts';

const first = ['Ines', 'Tomas', 'Mara', 'Leo', 'Aiko', 'Paula', 'Jonas', 'Rosa', 'Emil', 'Clara', 'Nuno', 'Yuki', 'Marta', 'Felix', 'Lena', 'Diego'];
const last = ['Duarte', 'Reyl', 'Lind', 'Moreau', 'Tanaka', 'Santos', 'Weber', 'Ortiz', 'Haas', 'Vidal', 'Costa', 'Mori', 'Brandt', 'Leroy', 'Pinto'];
const companies = ['Halden Clinics', 'Harbor Cafe', 'Quill Port', 'Tool Shelf', 'Northwind Bakery', 'Alder Works', 'Copper Lane'];

const at = <Item>(list: readonly Item[], place: number) => list[place % list.length] as Item;

function person(place: number): Person {
  const name = `${at(first, place)} ${at(last, Math.floor(place / first.length))}`;
  const company = at(companies, place * 3 + Math.floor(place / 11));
  const day = new Date(Date.UTC(2026, 11, 20) - ((place * 7919) % 400) * 86_400_000);
  return {
    id: String(place),
    name,
    address: `${name.toLowerCase().replace(' ', '.')}.${place}@${company.toLowerCase().replace(' ', '-')}.example`,
    maySend: place % 9 === 4 ? refusal : at(consents, place % 2),
    company,
    country: at(countries, place * 5 + Math.floor(place / 7)),
    role: at(roles, place + Math.floor(place / 5)),
    score: place % 23 === 0 ? null : (place * 37) % 101,
    heard: day.toISOString().slice(0, 10),
    source: at(sources, place),
    language: at(languages, place * 2),
  };
}

let everybody: readonly Person[] | undefined;
/** Made once, when somebody first asks for them. */
const people = () => (everybody ??= Array.from({ length: 100_000 }, (_none, place) => person(place)));

/** One page of the people a question asks for. */
export function answerPeople({ filters, sort, from, limit }: PeopleQuestion): PeoplePage {
  const found = sortRows(filterRows(people(), columns, filters), columns, sort);
  return {
    total: found.length,
    mayGetMail: found.filter(({ maySend }) => maySend !== refusal).length,
    rows: found.slice(from, from + limit),
  };
}

interface Run {
  chosen: readonly Person[];
  state: ActionState;
}
const number = (value: number) => value.toLocaleString('en-US');
/** Everybody whose number ends so has the tag already. */
const hasTag = (one: Person) => one.id.endsWith('7');
const refusedNames = ['Rosa Leroy', 'Emil Haas', 'Yuki Mori', 'Jonas Pinto', 'Clara Vidal', 'Diego Costa', 'Lena Brandt'];

function ask(chosen: Chosen): Run {
  const ids = new Set(chosen.kind === 'rows' ? chosen.ids : []);
  const all = chosen.kind === 'rows' ? people().filter(({ id }) => ids.has(id)) : filterRows(people(), columns, chosen.filters);
  const wanted = all.filter((one) => !hasTag(one));
  const leftOut = all.length - wanted.length;
  const state: ActionState = {
    kind: 'asking',
    sentence: `${number(wanted.length)} people get the tag Trial.`,
    examples: wanted.slice(0, 5).map(({ name }) => name),
    leftOut: leftOut > 0 ? [{ count: leftOut, why: 'they have the tag already' }] : [],
    start: `Add the tag to ${number(wanted.length)} people`,
  };
  return { chosen: all, state };
}

function advance(run: Run): ActionState {
  const { state } = run;
  if (state.kind !== 'working') return state;
  const step = Math.ceil(state.of / 5);
  const done = Math.min(state.of, state.done + step);
  if (done < state.of) return { ...state, done };
  const failed = Math.min(refusedNames.length, Math.floor(state.of / 100));
  const refused = refusedNames.slice(0, failed).map((name) => ({ name, why: 'was removed while the action ran' }));
  return { kind: 'finished', done: done - failed, leftOut: state.leftOut, failed, refused, undoUntil: '30 December' };
}

/** What each step makes of the run. The names of the steps are the addresses the page calls. */
const steps: Record<string, (run: Run) => ActionState> = {
  start: ({ chosen }) => {
    const of = chosen.filter((one) => !hasTag(one)).length;
    return { kind: 'working', of, done: 0, leftOut: chosen.length - of, failed: 0 };
  },
  stop: ({ state }) => {
    if (state.kind !== 'working') return state;
    return { kind: 'finished', wasStopped: true, done: state.done, leftOut: state.leftOut, failed: 0, refused: [], undoUntil: '30 December' };
  },
  undo: ({ state }) => {
    const count = state.kind === 'finished' ? state.done - 3 : 0;
    return { kind: 'undone', count, stays: '3 were changed by hand and stay' };
  },
};

/** The runs of each browser. Nothing is shared, so tests run side by side. */
const runs = new WeakMap<object, Run>();

/** The run of a browser after one call. Asking how far it is lets it go on. */
export function answerPeopleRun(browser: object, step: string, chosen?: Chosen): ActionState | null {
  if (step === 'ask' && chosen) runs.set(browser, ask(chosen));
  if (step === 'close') runs.delete(browser);
  const run = runs.get(browser);
  if (!run) return null;
  run.state = step === 'read' ? advance(run) : (steps[step]?.(run) ?? run.state);
  return run.state;
}
