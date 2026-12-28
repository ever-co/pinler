// SPDX-License-Identifier: Apache-2.0

/** A text, or two forms of it that depend on the number `count`. `{name}` marks a place to fill. */
export type Phrase = string | { readonly one: string; readonly other: string };
export type Catalogue = Readonly<Record<string, Phrase>>;

type Places<Text extends string> = Text extends `${string}{${infer Name}}${infer Rest}` ? Name | Places<Rest> : never;
type PlacesOf<Entry extends Phrase> = Entry extends string
  ? Places<Entry>
  : Entry extends { one: infer One extends string; other: infer Other extends string }
    ? 'count' | Places<One> | Places<Other>
    : never;

/** The values a text needs, read from the text itself. A text without places takes none. */
export type Values<Entry extends Phrase> = [PlacesOf<Entry>] extends [never]
  ? []
  : [values: { readonly [Name in PlacesOf<Entry>]: string | number }];

export interface Texts<Entries extends Catalogue = Catalogue> {
  readonly id: string;
  /** Fetches the catalogue once. The frame calls it before it draws a screen of the feature. */
  load(): Promise<void>;
  text<Key extends keyof Entries & string>(key: Key, ...values: Values<Entries[Key]>): string;
}

interface Languages<Entries extends Catalogue> {
  en: () => Promise<{ default: Entries }>;
}

const language = 'en';

function choose(phrase: Phrase, values: Readonly<Record<string, string | number>>): string {
  if (typeof phrase === 'string') return phrase;
  const form = new Intl.PluralRules(language).select(Number(values.count));
  if (form === 'one') return phrase.one;
  return phrase.other;
}

/** The finished text of a phrase. A place without a value is a mistake in the code, so it throws. */
export function fill(phrase: Phrase, values: Readonly<Record<string, string | number>> = {}): string {
  return choose(phrase, values).replace(/\{(\w+)\}/g, (_place, name: string) => {
    const value = values[name];
    if (value === undefined) throw new Error(`The text "${choose(phrase, values)}" needs a value for "${name}".`);
    return String(value);
  });
}

/** Words as a sentence lists them: "a, b, and c". */
export function listWords(words: Iterable<string>): string {
  return new Intl.ListFormat(language, { type: 'conjunction' }).format(words);
}

/** The texts of one package, fetched with its screens. English is the only language so far. */
export function defineTexts<const Entries extends Catalogue>(id: string, languages: Languages<Entries>): Texts<Entries> {
  let entries: Entries | undefined;
  let loading: Promise<void> | undefined;
  async function fetchEntries() {
    const module = await languages[language]();
    entries = module.default;
  }
  return {
    id,
    load() {
      loading ??= fetchEntries().catch((cause: unknown) => {
        // The next screen may try again: a lost connection must not stay for the life of the page.
        loading = undefined;
        throw cause;
      });
      return loading;
    },
    text(key, ...values) {
      if (!entries) throw new Error(`The texts of "${id}" are read before they are loaded.`);
      const phrase = entries[key];
      if (phrase === undefined) throw new Error(`The texts of "${id}" have no "${key}".`);
      return fill(phrase, values[0]);
    },
  };
}
