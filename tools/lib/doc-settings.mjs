// SPDX-License-Identifier: Apache-2.0
// Every setting an operator can use stands on a public page of the docs. A setting of `port/settings.csv` that no page
// names is listed in `tools/settings-without-page.json` with why nobody sets it. Settings that only tests read count
// as listed. A page may write `<PROVIDER>` for one word of a name, as in `PINLER_AUTH_<PROVIDER>_CLIENT_ID`.

export const WITHOUT_PAGE = "tools/settings-without-page.json";

const NAME = /(?<![A-Z0-9_])[A-Z][A-Z0-9]*(?:_(?:[A-Z0-9]+|<[A-Z]+>))*(?![A-Z0-9_])/g;

/** Tests whether a name fits what a page writes, where `<WORD>` stands for one word without an underscore. */
function fitting(written) {
  const pattern = written.replace(/<[A-Z]+>/g, "[A-Z0-9]+");
  return new RegExp(`^${pattern}$`);
}

/** The names the texts write: the plain ones, and a test for each that holds a placeholder. */
function writtenNames(texts) {
  const names = new Set(texts.flatMap((text) => text.match(NAME) ?? []));
  const patterns = [...names].filter((name) => name.includes("<")).map(fitting);
  return (key) => names.has(key) || patterns.some((pattern) => pattern.test(key));
}

const covers = (entry, key) => (entry.endsWith("*") ? key.startsWith(entry.slice(0, -1)) : entry === key);

/**
 * The settings without a page and without a reason, and the reasons nobody needs.
 * `ledger` holds `{ key, isOnlyForTests }`, `listed` the reasons by name, `texts` the public pages.
 */
export function settingProblems(ledger, listed, texts) {
  const isWritten = writtenNames(texts);
  const entries = Object.keys(listed);
  const missing = ledger.filter(({ key, isOnlyForTests }) => {
    return !isOnlyForTests && !isWritten(key) && !entries.some((entry) => covers(entry, key));
  });
  const unused = entries.filter((entry) => !ledger.some(({ key }) => covers(entry, key) && !isWritten(key)));
  return [
    ...missing.map(({ key }) => `no public docs page names the setting ${key}; describe it, or say why in ${WITHOUT_PAGE}`),
    ...unused.map((entry) => `${WITHOUT_PAGE}: ${entry} stands on a page or is no setting any more; take it out`),
  ];
}
