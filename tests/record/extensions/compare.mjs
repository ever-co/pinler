// SPDX-License-Identifier: Apache-2.0
// Compares a result with its golden value and names each field that differs, as `cases[3].output.observations[0].value`.
// A mark of the recorder (`<text:1>`, `<elapsedMs>`, `<key:2>`) stands for any value; `{$repeat, count}` for its text.

const isMark = (value) => typeof value === 'string' && /^<[A-Za-z]+(:\d+)?>$/.test(value);
const isRepeat = (value) => value !== null && typeof value === 'object' && typeof value.$repeat === 'string' && Number.isSafeInteger(value.count);

function memberPath(path, name) {
  if (typeof name === 'number') return path + '[' + name + ']';
  return path ? path + '.' + name : name;
}

function walk(golden, actual, path, found) {
  if (isMark(golden)) return;
  if (isRepeat(golden)) {
    if (actual !== golden.$repeat.repeat(golden.count)) found.push(path);
    return;
  }
  const bothLists = Array.isArray(golden) && Array.isArray(actual);
  const bothObjects = golden !== null && actual !== null && typeof golden === 'object' && typeof actual === 'object' && !Array.isArray(golden) && !Array.isArray(actual);
  if (bothLists) {
    if (golden.length !== actual.length) found.push(path + '.length');
    const shorter = Math.min(golden.length, actual.length);
    for (let at = 0; at < shorter; at += 1) walk(golden[at], actual[at], memberPath(path, at), found);
    return;
  }
  if (bothObjects) {
    for (const name of new Set([...Object.keys(golden), ...Object.keys(actual)])) {
      walk(golden[name], actual[name], memberPath(path, name), found);
    }
    return;
  }
  if (!Object.is(golden, actual)) found.push(path || '(the whole value)');
}

export function differences(golden, actual) {
  const found = [];
  walk(golden, actual, '', found);
  return found;
}
