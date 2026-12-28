// SPDX-License-Identifier: Apache-2.0
// Says which operations and which texts of the old server the recorded examples show.
const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const valueMark = /\{…\}/;

function operationMatcher({ method, path, operation }) {
  const parts = path.split(/\{[^}]+\}/).map(escaped);
  return { method, operation, values: parts.length - 1, pattern: new RegExp('^' + parts.join('[^/]+') + '$') };
}

// `operations` are the rows of port/operations.csv. A fixed path wins over one with a value in the same place.
export function countOperations(examples, operations) {
  const matchers = operations.map(operationMatcher).sort((left, right) => left.values - right.values);
  const counts = Object.fromEntries(operations.map(({ operation }) => [operation, { examples: 0, statuses: {} }]));
  const unknown = new Set();
  for (const { request, answer } of examples) {
    const found = matchers.find(({ method, pattern }) => method === request.method && pattern.test(request.path));
    if (!found) {
      unknown.add(request.method + ' ' + request.path + ' ' + answer.status);
      continue;
    }
    const count = counts[found.operation];
    count.examples += 1;
    count.statuses[answer.status] = (count.statuses[answer.status] ?? 0) + 1;
  }
  const withoutExample = operations.filter(({ operation }) => !counts[operation].examples)
    .map(({ method, path, operation }) => ({ operation, method, path }));
  return { withoutExample, outsideTheOperations: [...unknown].sort(), counts };
}

function* strings(value) {
  if (typeof value === 'string') yield value;
  else if (Array.isArray(value)) for (const member of value) yield* strings(member);
  else if (value && typeof value === 'object') for (const member of Object.values(value)) yield* strings(member);
}

// `texts` are the rows of port/texts.csv. Only the server's own texts can be in an answer. The list is per part of the
// rewrite, by the number the rows carry, then per old file.
export function textsWithoutExample(examples, texts) {
  const answered = new Set();
  for (const { answer } of examples) for (const text of strings(answer)) answered.add(text);
  const everything = [...answered].map((text) => text.replaceAll('\n', ' ')).join('\n');
  const isAnswered = (text) => {
    const pieces = text.replaceAll('\n', ' ').split(valueMark).map(escaped);
    return new RegExp(pieces.join('[^\\n]*?')).test(everything);
  };
  const missing = texts.filter(({ place, text }) => place === 'server' && !isAnswered(text));
  const perPart = Object.entries(Object.groupBy(missing, ({ owner }) => owner)).sort(([left], [right]) => left.localeCompare(right));
  return Object.fromEntries(perPart.map(([owner, rows]) => {
    const perFile = Object.entries(Object.groupBy(rows, ({ file }) => file));
    return [owner, Object.fromEntries(perFile.map(([file, found]) => [file, found.map(({ line, text }) => line + ': ' + text)]))];
  }));
}
