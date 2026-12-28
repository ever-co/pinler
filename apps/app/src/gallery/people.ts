// SPDX-License-Identifier: Apache-2.0
// The made-up people of the long table. The stand-in server filters and sorts them by the same columns.
import type { Column } from '@ever-pinler/kit-table/model';

export interface Person {
  id: string;
  name: string;
  address: string;
  maySend: string;
  company: string;
  country: string;
  role: string;
  score: number | null;
  heard: string;
  source: string;
  language: string;
}

export const refusal = 'Do not write';
export const consents = ['Subscribed', 'Asked us to write', refusal] as const;
export const countries = ['France', 'Germany', 'Japan', 'Mexico', 'Portugal', 'Spain'] as const;
export const roles = ['Buyer', 'Founder', 'Marketing', 'Operations', 'Press'] as const;
export const sources = ['Import of 2 December', 'Sign-up form', 'Written by hand'] as const;
export const languages = ['English', 'French', 'German', 'Portuguese', 'Spanish'] as const;

export const columns: readonly Column<Person>[] = [
  { id: 'name', label: 'Name', value: (person) => person.name, always: true, filterable: true, personal: true },
  { id: 'may', label: 'May get mail', value: (person) => person.maySend, kind: 'choice', choices: consents, filterable: true },
  { id: 'company', label: 'Company', value: (person) => person.company, filterable: true },
  { id: 'country', label: 'Country', value: (person) => person.country, kind: 'choice', choices: countries, filterable: true },
  { id: 'role', label: 'Role', value: (person) => person.role, kind: 'choice', choices: roles, filterable: true },
  { id: 'score', label: 'Score', value: (person) => person.score, kind: 'number', filterable: true },
  { id: 'heard', label: 'Last heard', value: (person) => person.heard },
  { id: 'source', label: 'Comes from', value: (person) => person.source, kind: 'choice', choices: sources, filterable: true },
  { id: 'language', label: 'Language', value: (person) => person.language, kind: 'choice', choices: languages, filterable: true },
  { id: 'address', label: 'E-mail', value: (person) => person.address },
];

export interface PeoplePage {
  total: number;
  /** Of the whole answer, those with an address that may get mail. */
  mayGetMail: number;
  rows: Person[];
}
