// SPDX-License-Identifier: Apache-2.0
// Case files in the form `crates/libs/golden-cases` reads: `{ from, cases: [{ name, input, output | error }] }`. Only the
// refusals the old code means to give are kept as `error`; any other error stops the generator, so a slip of the
// generator is never written down as an answer of the old code.

// Runs `run(...input)` for each entry and keeps its answer. `refusal(error)` says whether an error is one the old code
// gives on purpose.
export async function namedCases(run, entries, refusal = () => false) {
  const lines = [];
  for (const { name, input } of entries) {
    let answer;
    try {
      answer = { output: await run(...input) };
    } catch (error) {
      if (!refusal(error)) throw new Error((name ?? JSON.stringify(input)) + ': ' + error.message, { cause: error });
      answer = { error: error.message };
    }
    lines.push(JSON.stringify({ ...(name === undefined ? {} : { name }), input, ...answer }));
  }
  return lines;
}

export function caseFile(from, lines) {
  if (!lines.length) throw new Error('A case file without a case proves nothing: ' + from.join(', '));
  return '{\n"from": ' + JSON.stringify(from) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n';
}

// Writes the file and returns its cases, so the generator can count what they show.
export async function writeCases(tools, name, from, run, entries, refusal) {
  const lines = await namedCases(run, entries, refusal);
  tools.file(name + '.json', caseFile(from, lines));
  return lines.map((line) => JSON.parse(line));
}

export const each = (values) => values.map((value) => ({ input: [value] }));
