// SPDX-License-Identifier: Apache-2.0
// How a keyword is ranked as a headline to write.
const kinds = ['keyword', 'related-keyword', 'keyword-suggestion', 'keyword-gap'];
const volumes = [null, 0, 1, 10, 50, 100, 12_500];
const difficulties = [null, 0, 1, 33, 50, 100];

export default async function generate({ old, cases, seeded }) {
  const { suggestionScore } = await old('apps/api/dist/content-rules.js');
  const random = seeded(23);
  const byHand = ['keyword', 'keyword-gap'].flatMap((kind) =>
    volumes.flatMap((volume) => difficulties.map((difficulty) => ({ kind, volume, difficulty }))));
  const made = Array.from({ length: 60 }, () =>
    ({ kind: random.pick(kinds), volume: random.below(200_000), difficulty: random.below(1001) / 10 }));
  await cases('suggestion-score', ['apps/api/src/content-rules.ts'], suggestionScore, [...byHand, ...made].map((candidate) => [candidate]));
}
