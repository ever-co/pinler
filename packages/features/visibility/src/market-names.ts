// SPDX-License-Identifier: Apache-2.0

/** Codes that stand for groups, tests or parts of a country, which no prompt is asked from. */
const noCountries = new Set(['AC', 'CP', 'CQ', 'DG', 'EA', 'EU', 'EZ', 'IC', 'QO', 'TA', 'UN', 'XA', 'XB', 'ZZ']);
const letters = 'abcdefghijklmnopqrstuvwxyz';
const pairs = [...letters].flatMap((first) => [...letters].map((second) => first + second));

const regionNames = new Intl.DisplayNames(['en'], { type: 'region', fallback: 'none' });
const languageNames = new Intl.DisplayNames(['en'], { type: 'language', fallback: 'none' });

/** Whether a code is the one in use and no older name of another. */
const isCurrent = (locale: string) => Intl.getCanonicalLocales(locale)[0]?.toLowerCase() === locale.toLowerCase();

const byLabel = (one: { label: string }, other: { label: string }) => one.label.localeCompare(other.label, 'en');

/** The countries of the browser's own list, by name. */
export const countries = () =>
  pairs
    .map((pair) => pair.toUpperCase())
    .filter((code) => !noCountries.has(code) && isCurrent(`und-${code}`))
    .flatMap((code) => {
      const name = regionNames.of(code);
      return name ? [{ value: code, label: name }] : [];
    })
    .sort(byLabel);

/** The languages of the browser's own list, by name. */
export const languages = () =>
  pairs
    .filter(isCurrent)
    .flatMap((code) => {
      const name = languageNames.of(code);
      return name ? [{ value: code, label: name }] : [];
    })
    .sort(byLabel);

export const countryLabel = (code: string) => regionNames.of(code) ?? code;
export const languageLabel = (code: string) => languageNames.of(code) ?? code;
