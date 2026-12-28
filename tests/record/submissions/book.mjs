// SPDX-License-Identifier: Apache-2.0
// The cases of the submissions golden files, one file per old function. A case is `{ input, output }` or `{ input, error }`
// as `ever-pinler-golden-cases` reads them; `test` names the old test that asked the question, `note` what a made-up case
// is about. Nothing here is typed by hand: every answer comes from running the old code.

// JSON as the old code would send it: dates as their ISO text, `undefined` left out.
export function plain(value) {
  if (value === undefined) return undefined;
  return JSON.parse(JSON.stringify(value));
}

// The HTTP status an old refusal carries, when it carries one.
export function statusOf(error) {
  const status = error?.getStatus?.() ?? error?.status;
  if (typeof status === 'number') return status;
  return undefined;
}

function holdsFunction(value) {
  if (typeof value === 'function') return true;
  if (!value || typeof value !== 'object') return false;
  return Object.values(value).some(holdsFunction);
}

export function caseBook() {
  const files = new Map();
  const book = {
    // `input` is the list of values the function gets. `status` is the HTTP status of a refusal.
    add(name, from, { input, output, error, status, test, note }) {
      if (holdsFunction(input)) throw new Error(name + ' was given a function, which no file can hold.');
      const file = files.get(name) ?? { from: new Set(), lines: [] };
      for (const path of [from].flat()) file.from.add(path);
      if (file.from.size > 1) throw new Error(name + ' would hold answers of ' + [...file.from].join(' and '));
      const head = {};
      if (test) head.test = test;
      if (note) head.note = note;
      let answer = { output: plain(output) ?? null };
      if (error !== undefined) answer = { error };
      if (status !== undefined) answer.status = status;
      file.lines.push(JSON.stringify({ ...head, input: plain(input), ...answer }));
      files.set(name, file);
    },
    // Runs the old function and keeps its answer or the sentence of its error.
    async run(name, from, act, input, labels = {}) {
      if (typeof act !== 'function') throw new Error(name + ' was given no old function to run.');
      try {
        const output = await act(...input);
        book.add(name, from, { input, output, ...labels });
        return { output };
      } catch (error) {
        book.add(name, from, { input, error: error.message, status: statusOf(error), ...labels });
        return { error: error.message };
      }
    },
    outputs(name) {
      return (files.get(name)?.lines ?? []).map((line) => JSON.parse(line));
    },
    write(file) {
      for (const [name, { from, lines }] of files) {
        const head = '{\n"from": ' + JSON.stringify([...from].sort()) + ',\n"cases": [\n';
        file(name + '.json', head + lines.join(',\n') + '\n]\n}\n');
      }
    },
  };
  return book;
}
