// SPDX-License-Identifier: Apache-2.0
// The cases of the mentions golden files, one file per old function. A case is `{ input, output }` or `{ input, error }`
// as `ever-pinler-golden-cases` reads them; `test` names the old test that asked the question, `note` what a made-up case
// is about. Nothing here is typed by hand: every answer comes from running the old code.

// JSON as the old code would send it: dates as their ISO text, `undefined` left out.
export function plain(value) {
  if (value === undefined) return undefined;
  return JSON.parse(JSON.stringify(value));
}

export function holdsFunction(value) {
  if (typeof value === 'function') return true;
  if (!value || typeof value !== 'object') return false;
  if (value instanceof Date) return false;
  return Object.values(value).some(holdsFunction);
}

// A file of three cases or more that all get the same answer proves only that the made-up questions miss the rule.
function assertShowsAnswers(name, lines) {
  if (lines.length < 3) return;
  const answers = new Set(lines.map((line) => {
    const { output, error } = JSON.parse(line);
    return JSON.stringify({ output, error });
  }));
  if (answers.size === 1) throw new Error(name + ': all ' + lines.length + ' cases get the same answer.');
}

export function caseBook() {
  const files = new Map();
  const book = {
    // `input` is the list of values the function gets.
    add(name, from, { input, output, error, test, note, setup }) {
      if (holdsFunction(input)) throw new Error(name + ' was given a function, which no file can hold.');
      const file = files.get(name) ?? { from: new Set(), lines: [] };
      for (const path of [from].flat()) file.from.add(path);
      const head = {};
      if (test) head.test = test;
      if (note) head.note = note;
      // A case that builds the world of a recorded file, which a replay applies before the cases after it.
      if (setup) head.setup = setup;
      const answer = error === undefined ? { output: plain(output) ?? null } : { error };
      file.lines.push(JSON.stringify({ ...head, input: plain(input), ...answer }));
      files.set(name, file);
    },
    // Runs the old function and keeps its answer or the sentence of its error.
    async run(name, from, act, input, labels = {}) {
      try {
        const output = await act(...input);
        book.add(name, from, { input, output, ...labels });
        return { output };
      } catch (error) {
        book.add(name, from, { input, error: error.message, ...labels });
        return { error: error.message };
      }
    },
    outputs(name) {
      return (files.get(name)?.lines ?? []).map((line) => JSON.parse(line));
    },
    count(name) {
      return files.get(name)?.lines.length ?? 0;
    },
    names() {
      return [...files.keys()].sort();
    },
    write(file) {
      const counts = {};
      for (const [name, { from, lines }] of files) {
        assertShowsAnswers(name, lines);
        const head = '{\n"from": ' + JSON.stringify([...from].sort()) + ',\n"cases": [\n';
        file(name + '.json', head + lines.join(',\n') + '\n]\n}\n');
        counts[name] = lines.length;
      }
      return counts;
    },
  };
  return book;
}

// Where an old module was written, for the `from` of a file: its TypeScript source, not its build.
export function sourceOf(module) {
  return module.replace('/dist/', '/src/').replace(/\.js$/, '.ts');
}

export const kebab = (name) => name.replace(/[A-Z]/g, (letter) => '-' + letter.toLowerCase());
