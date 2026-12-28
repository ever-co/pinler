// SPDX-License-Identifier: Apache-2.0
// T903, the proof: every `assert` of `apps/api/test/alerts.test.mjs` and `apps/api/test/alert-sink-plugins.test.mjs`
// gets one name and the cases of this folder that carry it. The generator stops when an assert of the old files has no
// entry, when an entry names a line without an assert, or when a case it names is not in the files just written.
import { readFile } from 'node:fs/promises';
import { caseFile } from './messages.mjs';

const longTest = 'apps/api/test/alerts.test.mjs';
const loaderTest = 'apps/api/test/alert-sink-plugins.test.mjs';
const setup = 'a check of the old test itself, not of alerts';

// [line, name, [[file, case name], ...], note]
const checks = {
  [longTest]: [
    [46, 'the old test only asks its stand-in supplier', [], setup],
    [99, 'a run of the old test ends within its wait', [], setup],
    [101, 'a new project has no rules', [['routes.json', 'the rules of a new project']]],
    [102, 'a workspace without grants sees only the inbox', [['routes.json', 'the channels of a workspace without grants'],
      ['loader.json', 'the four bundled channels with their settings, granted to main']]],
    [106, 'a channel the workspace may not use is refused', [['routes.json', 'a channel not granted to the workspace']]],
    [115, 'another workspace cannot list the channels of a project', [['routes-access.json', 'the channels, the key of another workspace']]],
    [122, 'two equal rules asked at once are one rule', [['routes.json', 'the same rule asked twice at once']]],
    [125, 'the first rank run of a series gives no alert', [['rank-pairs.json', 'the five runs of the old test']]],
    [128, 'a move keeps the earlier position', [['rank-pairs.json', 'the five runs of the old test']]],
    [129, 'a move keeps the new position', [['rank-pairs.json', 'the five runs of the old test']]],
    [130, 'a move names the earlier run', [['rank-pairs.json', 'the five runs of the old test']]],
    [131, 'a move names the run that moved', [['rank-pairs.json', 'the five runs of the old test']]],
    [132, 'an alert to local-file is delivered', [['delivery.json', 'delivered at the first attempt'],
      ['local-file-on-disk.json', 'deliver, deliver again, then the same id with other bytes']]],
    [133, 'the earlier run of an alert can be read', [], 'the route of runs belongs to the research area; its exchange is in tests/golden/api/alerts.jsonl'],
    [136, 'the receipt carries the id of the alert', [['local-file-on-disk.json', 'deliver, deliver again, then the same id with other bytes']]],
    [137, 'the receipt carries the run that moved', [['local-file-on-disk.json', 'deliver, deliver again, then the same id with other bytes']]],
    [138, 'the receipt holds exactly the members of the event', [['local-file-on-disk.json', 'deliver, deliver again, then the same id with other bytes']]],
    [152, 'a run asked again with the same key is the same run', [], 'runs belong to the research area; its exchange is in tests/golden/api/alerts.jsonl'],
    [156, 'five runs of the old test give one alert', [['rank-pairs.json', 'the five runs of the old test']]],
    [157, 'reading an alert twice keeps the first time', [['routes.json', 'mark it read again keeps the first time']]],
    [161, 'an alert cannot be read through another project', [['routes.json', 'mark read through another project of the workspace']]],
    [162, 'another workspace cannot list the alerts', [['routes.json', 'the alerts of a project of another workspace']]],
    [163, 'a rule cannot be paused through another project', [['routes.json', 'a rule of this workspace asked through another project']]],
    [170, 'a paused rule gives no alert for a failed run', [['rank-pairs.json', 'a paused rule for failed runs queues nothing']]],
    [174, 'a failure alert names its run', [['rank-pairs.json', 'a failed run gives an alert to a rule for failed runs']]],
    [175, 'a failure alert names the provider of its run', [['routes.json', 'the alerts of the project, newest first']]],
    [176, 'a failure alert names the capability of its run', [['routes.json', 'the alerts of the project, newest first']]],
    [177, 'a failure alert of a run asked by hand has no schedule', [['routes.json', 'the alerts of the project, newest first']]],
    [178, 'a failure alert has no earlier run', [['rank-pairs.json', 'a failed run gives an alert to a rule for failed runs']]],
    [179, 'a failure alert keeps the channel of its rule', [['routes.json', 'the alerts of the project, newest first']]],
    [187, 'a receipt is not written twice after a stop', [['delivery.json', 'a server that stops after the channel received the alert'],
      ['local-file-deliveries.json', 'the same event again, the same bytes on the disk']]],
    [188, 'an alert is delivered after a server stopped', [['delivery.json', 'a server that stops after the channel received the alert']]],
    [197, 'a withdrawn grant suppresses the delivery', [['delivery.json', 'a grant withdrawn before the first attempt']]],
    [198, 'a retry without a channel to hand out is refused', [['routes.json', 'retry an inbox alert'],
      ['routes.json', 'retry a failed alert of a paused rule']], 'the app reads its grants at start; the same branch refuses the inbox'],
    [206, 'each failure counts one attempt', [['delivery.json', 'three failures with both pauses']]],
    [207, 'the third failure is final', [['delivery.json', 'three failures with both pauses']]],
    [212, 'a retried alert is delivered', [['routes.json', 'retry a failed alert'], ['delivery.json', 'a failure, then delivered']]],
    [217, 'a schedule is made', [], 'schedules belong to the research area'],
    [225, 'a failed run of a schedule gives an alert', [], 'open: a run of a schedule is made by the scheduler of the research area'],
    [226, 'that alert is a failure alert', [['rank-pairs.json', 'a failed run gives an alert to a rule for failed runs']]],
    [227, 'that alert names the schedule of its run', [], 'open: see line 225'],
  ],
  [loaderTest]: [
    [22, 'the bundled channels are listed by name for a workspace with grants',
      [['loader.json', 'the four bundled channels with their settings, granted to main']]],
    [31, 'a workspace without grants sees only the inbox', [['loader.json', 'the four bundled channels with their settings, granted to main']]],
    [35, 'a workspace without grants gets no channel', [['loader.json', 'the four bundled channels with their settings, granted to main']]],
  ],
};

function caseNames(text) {
  return new Set(JSON.parse(text).cases.map((item) => item.name));
}

export async function oldCheckFiles(tools, written) {
  const lines = [];
  for (const [file, entries] of Object.entries(checks)) {
    const source = (await readFile(tools.oldPath(file), 'utf8')).split('\n');
    const asserted = source.flatMap((text, at) => (/\bassert\.\w+\(/.test(text) ? [at + 1] : []));
    const named = entries.map(([line]) => line);
    const missing = asserted.filter((line) => !named.includes(line));
    const stale = named.filter((line) => !asserted.includes(line));
    if (missing.length || stale.length) {
      throw new Error(file + ': asserts without a name at ' + missing.join(', ') + '; names without an assert at ' + stale.join(', ') + '.');
    }
    for (const [line, name, carriedBy, note] of entries) {
      for (const [golden, caseName] of carriedBy) {
        if (!written.has(golden) || !caseNames(written.get(golden)).has(caseName)) {
          throw new Error(file + ':' + line + ' names the case "' + caseName + '" of ' + golden + ', which is not written.');
        }
      }
      const entry = { name, input: [{ file, line }], output: carriedBy.map(([golden, caseName]) => ({ file: golden, case: caseName })) };
      if (note) entry.output.push({ note });
      lines.push(entry);
    }
  }
  tools.file('old-test-checks.json', caseFile([longTest, loaderTest], [
    'One name for each assert of the two old tests, with the cases of this folder that carry it. An assert with no case and a',
    'note is a check of the old test itself, or belongs to another area, or is open; the log of the lane lists the open ones.',
  ], lines));
  return { 'old-test-checks': lines.length };
}
