// SPDX-License-Identifier: Apache-2.0
// How a recorded file of the old API is written: one case per request, in the order they were sent, on one world that
// the setup cases build. A case's input is the request with its name and the moment of the clock; its output is the
// status and body of the old answer. Ids the bench database made read `<id:N>` in the order the file first shows them.
import { idMarks } from './old-app.mjs';

export const unknownProject = '0f1e2d3c-4b5a-4968-8776-655443322110';

// The rows a list shows, for the cases that are meant to show some.
function rowsOf(body) {
  return body?.pages ?? body?.suggestions ?? body?.questions;
}

// A read that is meant to show rows and shows none proves nothing, so it stops the generator; a case that shows none on
// purpose says so with `empty`.
function assertShows(name, answer, empty) {
  const rows = rowsOf(answer.body);
  if (answer.status !== 200 || !Array.isArray(rows)) return;
  if (empty && rows.length) throw new Error('The case "' + name + '" is meant to show nothing and shows ' + rows.length + ' rows.');
  if (!empty && !rows.length) throw new Error('The case "' + name + '" is meant to show rows and shows none.');
}

// A recorder of one file. `ask` sends a request and keeps it; `setup` keeps what built the world.
export function apiFile(bench, book, file, from) {
  const marks = idMarks();
  let moment;

  async function at(when) {
    if (when === undefined || when === moment) return;
    moment = when;
    await bench.setMoment(when);
  }

  async function ask(item) {
    const { name, when, empty, test, note, setup, expect, ...request } = item;
    if (request.bodyText !== undefined) delete request.body;
    await at(when);
    const answer = await bench.request({ as: 'alpha', ...request });
    if (expect !== undefined && answer.status !== expect) {
      throw new Error('The case "' + name + '" answered ' + answer.status + ', not ' + expect + ': ' + JSON.stringify(answer.body));
    }
    const reads = (request.method ?? 'GET') === 'GET' || request.path.endsWith('/suggestions');
    if (reads) assertShows(name, answer, empty);
    const as = 'as' in request ? request.as : 'alpha';
    const input = marks({ name, at: moment, ...request, as });
    book.add(file, from, { input: [input], output: marks(answer), test, note, setup });
    return answer;
  }

  // A step that is no request: the research queue worked once, or a row the old code reads but no route here writes.
  async function step(name, setup, act, shown = null) {
    const done = await act();
    book.add(file, from, { input: [marks({ name, at: moment, step: setup })], output: marks(shown ?? done ?? null), setup });
    return done;
  }

  return { ask, step, at, now: () => moment };
}
