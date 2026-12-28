// SPDX-License-Identifier: Apache-2.0
// What the old `planMetering` answers before a run: metered runs, planned calls and units, or the refusal. A refusal
// that is the technical list of the checking library also gets the sentence the port gives instead, marked as a fix.
import { expand, planCases, project, projects, unknownOperations } from './inputs.mjs';
import { fixSentence, issuesOf, technicalList } from './sentences.mjs';

const providerFiles = 'packages/providers/dist/';

// The port names the field by its label: the label of the operation field, or the field the case changed.
function labelsOf(fields, field) {
  return (path) => {
    const name = path.length ? String(path[0]) : field;
    return fields.find((entry) => entry.name === name)?.label ?? name;
  };
}

function answerOf(plan, fields, field) {
  try {
    return { output: plan() };
  } catch (error) {
    const issues = issuesOf(error);
    if (!issues) return { error: error.message };
    const fix = { sentence: fixSentence(issues, labelsOf(fields, field)), why: technicalList };
    return { error: error.message, issues, fix };
  }
}

function fieldsOf(index, id, operation) {
  try {
    return index.describeProvider(id).operations[operation]?.fields ?? [];
  } catch {
    return [];
  }
}

const isMarket = (operation) => operation === 'market-sources' || operation === 'market-history';

export async function plans({ old }) {
  const index = await old(providerFiles + 'index.js');
  const cases = [];
  for (const [id, operation, inputs] of planCases) {
    const fields = fieldsOf(index, id, operation);
    for (const { field, input } of inputs) {
      const plan = () => index.planMetering(id, operation, expand(input), project);
      cases.push({ provider: id, operation, ...(field && { field }), input, project, ...answerOf(plan, fields, field) });
    }
    if (!isMarket(operation)) continue;
    const base = inputs[0].input;
    for (const other of [undefined, ...projects.slice(1)]) {
      const plan = () => index.planMetering(id, operation, expand(base), other);
      cases.push({ provider: id, operation, input: base, project: other ?? 'none', ...answerOf(plan, fields) });
    }
  }
  for (const [id, operation] of unknownOperations) {
    cases.push({ provider: id, operation, input: {}, project, ...answerOf(() => index.planMetering(id, operation, {}, project), []) });
  }
  return { cases, counts: plannedCounts(index) };
}

// The range of a planned count, through an operator provider that plans what its input says.
function plannedCounts(index) {
  index.registerProvider({
    version: 1, id: 'g22-counter', name: 'Counter', configured: () => true, run: async () => ({ observations: [], recommendations: [] }),
    operations: { count: { metered: true, metering: 'per-call', description: 'Count', fields: [] } },
    planMeteredCalls: (_operation, input) => (input.count === 'not a number' ? Number.NaN : input.count),
  });
  const counts = [0, 1, 2, 2147483646, 2147483647, 9007199254740991, 9007199254740992, 1.5, -1, '3', null, true, 'not a number'];
  return counts.map((count) => ({ count, ...answerOf(() => index.planMetering('g22-counter', 'count', { count }, project), []) }));
}
