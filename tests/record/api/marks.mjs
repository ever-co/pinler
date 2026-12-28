// SPDX-License-Identifier: Apache-2.0
// Compares the same value in two recordings. What is equal stays as it is, so the new server has to give it too. What
// differs (an id, a time, a key, a port) becomes a numbered mark, and two places share a mark only when they are equal in
// both recordings: an id made in one answer is still the id a later request names.
const day = 86_400_000;
const nearDays = 400;
const patterns = {
  session: /(?<=\b(?:PinlerSession|Bearer) )[^\s"]{16,}/,
  origin: /https?(?::|%3A)(?:\/|%2F){2}(?:127\.0\.0\.1|localhost)(?::|%3A)\d+/,
  time: /\b20\d\d-\d\d-\d\d[T ]\d\d(?::|%3A)\d\d(?::|%3A)\d\d(?:\.\d{1,6})?(?:Z|[+-]\d\d(?::?\d\d)?)?/,
  id: /\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b/,
  hash: /(?<![0-9a-zA-Z])[0-9a-f]{32,}(?![0-9a-zA-Z])/,
  // A prefix the API puts before a secret says what the secret is for, so it stays readable.
  token: /(?<=(?<![0-9a-zA-Z_-])(?:[a-z]{2,8}_)?)(?![a-z]{2,8}_[0-9a-zA-Z_-]{16})(?=[0-9A-Z_-]*[a-z])(?=[0-9a-z_-]*[A-Z])[0-9a-zA-Z_-]{20,}(?![0-9a-zA-Z_-])/,
  epoch: /\b1[5-9]\d{8}(?:\d{3})?\b/,
};
const kinds = Object.keys(patterns);
const varying = new RegExp(kinds.map((kind) => '(?<' + kind + '>' + patterns[kind].source + ')').join('|'), 'g');
const cookieContent = /(?<==)[^;\s]{16,}/g;
const calendarDay = /\b20\d\d-\d\d-\d\d(?=T|\b)/g;
const secretLength = 16;

const kindOf = (groups) => kinds.find((kind) => groups[kind] !== undefined);

// `source` is the text of the old code and its tests: a value written there is no accident of one recording.
export function writtenIn(source) {
  const known = new Map();
  return (value) => {
    if (!known.has(value)) known.set(value, source.includes(value));
    return known.get(value);
  };
}

// Cuts a text into what stays and what may vary.
function pieces(text, isWritten) {
  const found = [];
  let from = 0;
  for (const match of text.matchAll(varying)) {
    if (isWritten(match[0])) continue;
    found.push({ before: text.slice(from, match.index), kind: kindOf(match.groups), value: match[0] });
    from = match.index + match[0].length;
  }
  return { found, after: text.slice(from) };
}

// What a value looks like when everything that may vary is left out. Two recordings of one request look the same.
export function look(value, isWritten) {
  if (typeof value === 'string') {
    const { found, after } = pieces(value, isWritten);
    return found.map(({ before, kind }) => before + '<' + kind + '>').join('') + after;
  }
  if (typeof value === 'number') return look(String(value), isWritten) === String(value) ? value : '<epoch>';
  if (Array.isArray(value)) return value.map((member) => JSON.stringify(look(member, isWritten))).sort();
  if (value === null || typeof value !== 'object') return value;
  return Object.fromEntries(Object.entries(value).map(([name, member]) => [look(name, isWritten), look(member, isWritten)]));
}

// Remembers which value of the second recording stood where a value of the first did. The first place decides: it is the
// answer that made the value, while a later list can come in another order.
export function partners(isWritten) {
  const met = new Map();
  const pairsOf = (first, second) => {
    const [left, right] = [first, second].map((text) => pieces(text, isWritten).found);
    return left.map(({ value }, at) => [value, right[at]?.value]);
  };
  return {
    agree: (first, second) => pairsOf(first, second).every(([value, other]) => !met.has(value) || met.get(value) === other),
    learn(first, second) {
      for (const [value, other] of pairsOf(first, second)) if (!met.has(value)) met.set(value, other);
    },
  };
}

// `names` gives a readable mark to known values: [{ name, first, second }]. `recordedAt` is the day of both recordings.
export function markBook({ isWritten, recordedAt, names = [] }) {
  const marks = new Map();
  const counts = new Map();
  const today = Date.parse(recordedAt.slice(0, 10));
  const key = (first, second) => first + '\n' + second;
  for (const { name, first, second } of names) marks.set(key(first, second), { first, second, mark: '<' + name + '>' });

  function mark(kind, first, second) {
    const pair = key(first, second);
    if (!marks.has(pair)) {
      const count = (counts.get(kind) ?? 0) + 1;
      counts.set(kind, count);
      marks.set(pair, { first, second, mark: '<' + kind + ':' + count + '>' });
    }
    return marks.get(pair).mark;
  }

  // Both recordings ran on one day, so a date they share can still be counted from that day.
  function days(text) {
    return text.replace(calendarDay, (value) => {
      const away = Math.round((Date.parse(value) - today) / day);
      const stays = Number.isNaN(away) || Math.abs(away) > nearDays || isWritten(value);
      if (stays) return value;
      return '<day:' + (away > 0 ? '+' : '') + away + '>';
    });
  }

  // Secrets can hold signs no pattern expects, so a value that has a mark is looked for first.
  function withKnown(first, second) {
    let pair = [first, second];
    for (const known of marks.values()) {
      const isLong = known.first.length >= secretLength;
      const isInBoth = isLong && pair[0].includes(known.first) && pair[1].includes(known.second);
      if (isInBoth) pair = [pair[0].replaceAll(known.first, known.mark), pair[1].replaceAll(known.second, known.mark)];
    }
    return pair;
  }

  function text(firstValue, secondValue) {
    if (firstValue === secondValue) return days(firstValue);
    const [first, second] = withKnown(firstValue, secondValue);
    if (first === second) return days(first);
    const [left, right] = [pieces(first, isWritten), pieces(second, isWritten)];
    const isAlike = left.after === right.after && left.found.length === right.found.length
      && left.found.every(({ before, kind }, at) => before === right.found[at].before && kind === right.found[at].kind);
    if (!isAlike) return mark('text', first, second);
    const parts = left.found.map(({ before, kind, value }, at) => {
      const other = right.found[at].value;
      return days(before) + (value === other ? days(value) : mark(kind, value, other));
    });
    return parts.join('') + days(left.after);
  }

  function list(first, second) {
    const looks = second.map((member) => JSON.stringify(look(member, isWritten)));
    const free = new Set(second.keys());
    return first.map((member, at) => {
      const wanted = JSON.stringify(look(member, isWritten));
      const same = looks[at] === wanted && free.has(at) ? at : [...free].find((other) => looks[other] === wanted);
      const position = same ?? at;
      free.delete(position);
      return json(member, second[position]);
    });
  }

  function json(first, second) {
    if (typeof first === 'string' && typeof second === 'string') return text(first, second);
    if (Array.isArray(first) && Array.isArray(second)) return list(first, second);
    const areObjects = first && second && typeof first === 'object' && typeof second === 'object';
    if (areObjects) {
      const others = Object.entries(second);
      return Object.fromEntries(Object.entries(first).map(([name, member], at) => {
        const [otherName, other] = Object.hasOwn(second, name) ? [name, second[name]] : others[at];
        return [text(name, otherName), json(member, other)];
      }));
    }
    if (first === second) return first;
    return mark(typeof first === 'number' ? 'number' : 'value', String(first), String(second));
  }

  // The signature of a cookie holds signs the other patterns do not, so its whole content gets one mark.
  function cookie(first, second) {
    const contents = [...second.matchAll(cookieContent)].map(([content]) => content);
    let at = 0;
    return first.replace(cookieContent, (content) => {
      const other = contents[at];
      at += 1;
      return content === other ? content : mark('cookie', content, other);
    });
  }

  return { text, json, cookie };
}
