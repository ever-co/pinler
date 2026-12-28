// SPDX-License-Identifier: Apache-2.0
// The sentence the port gives in place of a refusal that is the technical list of the checking library: each field
// named by its label, then what is wrong with it. A message the old code wrote itself is kept as it is.

const keptMembers = ['code', 'path', 'message', 'origin', 'minimum', 'maximum', 'inclusive', 'expected', 'values', 'format', 'keys'];

export function issuesOf(error) {
  if (!Array.isArray(error?.issues)) return undefined;
  return error.issues.map((issue) => Object.fromEntries(keptMembers.filter((name) => issue[name] !== undefined)
    .map((name) => [name, issue[name]])));
}

// The default sentences of the checking library. Any other message was written in the old code and is kept.
const libraryWords = /^(Invalid|Too small|Too big|Expected|Required|Unrecognized)/;

function problemOf(issue) {
  if (!libraryWords.test(issue.message)) return issue.message.replace(/\.$/, '').replace(/^./, (first) => first.toLowerCase());
  const isText = issue.origin === 'string';
  const isNumber = issue.origin === 'number' || issue.origin === 'int';
  const isList = issue.origin === 'array';
  if (issue.code === 'too_small' && isText && issue.minimum === 1) return 'enter a value';
  if (issue.code === 'too_small' && isText) return 'use at least ' + issue.minimum + ' characters';
  if (issue.code === 'too_big' && isText) return 'use at most ' + issue.maximum + ' characters';
  if (issue.code === 'too_small' && isNumber && issue.inclusive === false) return 'enter more than ' + issue.minimum;
  if (issue.code === 'too_small' && isNumber) return 'enter ' + issue.minimum + ' or more';
  if (issue.code === 'too_big' && isNumber) return 'enter ' + issue.maximum + ' or less';
  if (issue.code === 'too_small' && isList) return 'add at least ' + issue.minimum;
  if (issue.code === 'too_big' && isList) return 'keep at most ' + issue.maximum;
  if (issue.code === 'invalid_type' && issue.expected === 'int') return 'enter a whole number';
  if (issue.code === 'invalid_type' && issue.expected === 'number') return 'enter a number';
  if (issue.code === 'invalid_type' && issue.expected === 'string') return 'enter a text';
  if (issue.code === 'invalid_type' && issue.expected === 'array') return 'give a list';
  if (issue.code === 'invalid_type' && issue.expected === 'object') return 'give an object';
  if (issue.code === 'invalid_value') return 'choose one of ' + issue.values.join(', ');
  if (issue.code === 'invalid_format' && issue.format === 'hostname') return 'enter a domain name such as example.com';
  if (issue.code === 'invalid_format' && issue.format === 'date') return 'enter a date as YYYY-MM-DD';
  if (issue.code === 'invalid_format') return 'enter it in the expected form';
  if (issue.code === 'unrecognized_keys') return 'remove ' + issue.keys.join(', ') + ', which is not allowed here';
  if (issue.code === 'invalid_key') return 'start each name with a small letter, then letters, digits, - or _';
  return 'check this value';
}

// One sentence per field, in the order of the issues; `labelOf` names the field of an issue path.
export function fixSentence(issues, labelOf) {
  const sentences = [];
  for (const issue of issues) {
    const sentence = labelOf(issue.path) + ': ' + problemOf(issue) + '.';
    if (!sentences.includes(sentence)) sentences.push(sentence);
  }
  return sentences.join(' ');
}

export const technicalList = 'the old refusal is the technical list of the checking library';
