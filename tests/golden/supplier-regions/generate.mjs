// SPDX-License-Identifier: Apache-2.0
// The place the old client of the keyword supplier names for a market, for every code of two letters.
const from = 'packages/providers/src/dataforseo.ts';
const letters = Array.from({ length: 26 }, (_, index) => String.fromCharCode(65 + index));
const codes = letters.flatMap((first) => letters.map((second) => first + second));

export default async function regions({ file, old }) {
  const { geo } = await old('packages/providers/dist/dataforseo.js', ['geo']);
  const placeOf = (market) => geo({}, { market, language: 'en' }).location_name;
  // A code the old language does not know stays as it is, so only the others are written.
  const named = codes.filter((code) => placeOf(code) !== code);
  const lines = named.map((code) => JSON.stringify(code) + ': ' + JSON.stringify(placeOf(code)));
  const asWritten = ['gb', 'Gb', ' us ', 'qq', 'United Kingdom', ' Leeds, England ', 'GBR', 'g1'];
  const others = asWritten.map((market) => JSON.stringify([market, placeOf(market)]));
  file('names.json', '{\n"from": ' + JSON.stringify(from) + ',\n"named": {\n' + lines.join(',\n')
    + '\n},\n"asWritten": [\n' + others.join(',\n') + '\n]\n}\n');
}
