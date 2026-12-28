// SPDX-License-Identifier: Apache-2.0
// How the research generator writes a file of cases: one line per case, with the name of the rule it shows, the input the
// old function got, and what it answered or the sentence and status it refused with.

// Nest refusals carry their status beside the sentence; the status is part of what a port must keep.
export function answerOf(error) {
  const status = typeof error?.getStatus === 'function' ? error.getStatus() : undefined;
  return status === undefined ? { error: error.message } : { error: error.message, status };
}

async function outcome(run, input) {
  try {
    return { output: await run(...input) };
  } catch (error) {
    return answerOf(error);
  }
}

// `inputs` holds `[name, ...values]` lists; the name says which rule or edge the case shows.
export async function namedCases(file, name, from, run, inputs) {
  const lines = [];
  for (const [caseName, ...input] of inputs) {
    lines.push(JSON.stringify({ name: caseName, input, ...(await outcome(run, input)) }));
  }
  file(name + '.json', '{\n"from": ' + JSON.stringify(from) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n');
  return lines.length;
}

// A file that is one answer rather than a list of cases: rows of a query step or a whole answer of a figure.
export function document(file, name, from, body) {
  file(name + '.json', JSON.stringify({ from, ...body }, null, 1) + '\n');
}
