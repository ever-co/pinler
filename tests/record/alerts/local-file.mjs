// SPDX-License-Identifier: Apache-2.0
// T906 and T911: what the old `local-file` channel does on the disk. The old module has no test of its own, so every line
// of it gets a case here. A stand-in disk answers its calls in the order it makes them, with paths as on Linux, where the
// old server ran; the random part of the hidden name comes from a counter. One more file runs the module on the real disk
// of this machine, to show the bytes and that no hidden file stays behind.
import { mkdtemp, readdir, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, posix } from 'node:path';
import { asWritten } from './deliver.mjs';
import { eventOf, ids } from './events.mjs';
import { caseFile } from './messages.mjs';
import { loadChannel, wholeText, withBuiltins, withSettings } from './stand-ins.mjs';

const from = ['packages/plugins/alert-file/index.mjs'];
const folder = '/srv/pinler/alerts';
const signalName = 'the signal of the delivery';

function systemError(code, syscall, path, dest) {
  const words = { EEXIST: 'file already exists', EACCES: 'permission denied', ENOSPC: 'no space left on device',
    EPERM: 'operation not permitted', EIO: 'i/o error', ENOENT: 'no such file or directory' };
  const target = dest === undefined ? "'" + path + "'" : "'" + path + "' -> '" + dest + "'";
  return Object.assign(new Error(code + ': ' + words[code] + ', ' + syscall + ' ' + target), { code, syscall, path, dest });
}

// `script.fails`: { mkdir, open, write, sync, link, read, unlink } with an error code; `script.stopDuring`: 'write' or 'sync';
// `script.files`: what the disk holds before the delivery.
function diskStandIn(script, controller) {
  const files = new Map(Object.entries(script.files ?? {}));
  const calls = [];
  const fail = (step, path, dest) => {
    if (script.fails?.[step]) throw systemError(script.fails[step], step, path, dest);
  };
  const stop = () => controller.abort(new Error('The deadline of the delivery passed.'));
  function handle(path) {
    return {
      async writeFile(data, options) {
        calls.push(['write', path, data, options?.signal === controller.signal ? signalName : 'no signal']);
        if (script.stopDuring === 'write') {
          stop();
          throw Object.assign(new Error('The operation was aborted'), { name: 'AbortError', cause: controller.signal.reason });
        }
        fail('write', path);
        files.set(path, data);
      },
      async sync() {
        calls.push(['sync', path]);
        if (script.stopDuring === 'sync') stop();
        fail('sync', path);
      },
      async close() {
        calls.push(['close', path]);
      },
    };
  }
  const disk = {
    async mkdir(path, options) {
      calls.push(['mkdir', path, options]);
      fail('mkdir', path);
    },
    async open(path, flags, mode) {
      calls.push(['open', path, flags, '0' + mode.toString(8)]);
      fail('open', path);
      if (files.has(path)) throw systemError('EEXIST', 'open', path);
      files.set(path, '');
      return handle(path);
    },
    async link(path, dest) {
      calls.push(['link', path, dest]);
      fail('link', path, dest);
      if (files.has(dest)) throw systemError('EEXIST', 'link', path, dest);
      files.set(dest, files.get(path));
    },
    async readFile(path, encoding) {
      calls.push(['readFile', path, encoding]);
      fail('read', path);
      if (!files.has(path)) throw systemError('ENOENT', 'open', path);
      return files.get(path);
    },
    async unlink(path) {
      calls.push(['unlink', path]);
      fail('unlink', path);
      files.delete(path);
    },
  };
  return { disk, calls, files };
}

function counterUuids() {
  let count = 0;
  return () => {
    count += 1;
    return '00000000-0000-4000-8000-' + String(count).padStart(12, '0');
  };
}

async function deliverToStandIn(oldPath, item) {
  const sink = await loadChannel(oldPath, 'alert-file', {});
  const controller = new AbortController();
  if (item.abort === 'before') controller.abort(new Error('The deadline of the delivery passed.'));
  const { disk, calls, files } = diskStandIn(item, controller);
  const swaps = { 'node:fs/promises': disk, 'node:path': { join: posix.join, isAbsolute: posix.isAbsolute },
    'node:crypto': { randomUUID: counterUuids() } };
  let outcome;
  try {
    await withSettings(item.settings, () => withBuiltins(swaps,
      () => sink.deliver(asWritten(item.event), { signal: controller.signal })));
    outcome = { delivered: true };
  } catch (error) {
    outcome = { error: wholeText(error.message) };
  }
  return { ...outcome, calls, files: Object.fromEntries(files) };
}

const event = eventOf('rank-changed', { earlierRun: true });
const failed = eventOf('run-failed');
const at = { PINLER_ALERT_FILE_DIR: folder };
const target = posix.join(folder, ids.project, ids.alert + '.json');
const bytes = JSON.stringify(event) + '\n';

const items = [
  ['a rank change in a new folder', {}],
  ['a failed check', { event: failed }],
  ['every kind is written as it came: a later kind', { event: eventOf('budget-exceeded') }],
  ['the same event again, the same bytes on the disk', { files: { [target]: bytes } }],
  ['the same id, other bytes on the disk', { files: { [target]: JSON.stringify(failed) + '\n' } }],
  ['the same bytes without the line end', { files: { [target]: JSON.stringify(event) } }],
  ['no folder set', { settings: {} }],
  ['an empty folder', { settings: { PINLER_ALERT_FILE_DIR: '' } }],
  ['a relative folder', { settings: { PINLER_ALERT_FILE_DIR: 'alerts' } }],
  ['a folder with a space before it', { settings: { PINLER_ALERT_FILE_DIR: ' ' + folder } }],
  ['a folder with a space after it is used as it is', { settings: { PINLER_ALERT_FILE_DIR: folder + ' ' } }],
  ['a folder written for Windows', { settings: { PINLER_ALERT_FILE_DIR: 'C:\\alerts' } }],
  ['a folder with a name that is not Latin', { settings: { PINLER_ALERT_FILE_DIR: '/srv/пинлер/通知' } }],
  ['a folder with dots', { settings: { PINLER_ALERT_FILE_DIR: '/srv/pinler/../alerts/./x' } }],
  ['an id that is no uuid', { event: { ...event, id: 'not-a-uuid' } }],
  ['a project id with a path', { event: { ...event, projectId: '../../etc' } }],
  ['ids in capitals', { event: { ...event, id: ids.alert.toUpperCase(), projectId: ids.project.toUpperCase() } }],
  ['a run id that is no uuid is written all the same', { event: { ...event, runId: 'not-a-uuid' } }],
  ['version 2 and a kind with a line break are written all the same', { event: { ...event, version: 2, trigger: 'a\nb' } }],
  ['a kind that is not Latin is written as UTF-8', { event: { ...event, trigger: 'ранг-изменён' } }],
  ['stopped before it starts', { abort: 'before' }],
  ['stopped before it starts, with no folder: the folder is named first', { abort: 'before', settings: {} }],
  ['stopped while writing', { stopDuring: 'write' }],
  ['stopped between the write and the link', { stopDuring: 'sync' }],
  ['the folder cannot be made', { fails: { mkdir: 'EACCES' } }],
  ['the hidden file cannot be opened', { fails: { open: 'ENOSPC' } }],
  ['the write fails', { fails: { write: 'ENOSPC' } }],
  ['the flush fails', { fails: { sync: 'EIO' } }],
  ['a disk without hard links', { fails: { link: 'EPERM' } }],
  ['the file on the disk cannot be read back', { files: { [target]: bytes }, fails: { read: 'EACCES' } }],
  ['the hidden file cannot be removed after a good write', { fails: { unlink: 'EPERM' } }],
];

async function realDiskCase(oldPath) {
  const base = await mkdtemp(join(tmpdir(), 'g26-alert-file-'));
  const steps = [];
  try {
    const sink = await loadChannel(oldPath, 'alert-file', {});
    const project = join(base, ids.project);
    const deliver = async (what, delivered) => {
      let outcome = { delivered: true };
      try {
        await withSettings({ PINLER_ALERT_FILE_DIR: base },
          () => sink.deliver(asWritten(delivered), { signal: new AbortController().signal }));
      } catch (error) {
        outcome = { error: error.code };
      }
      const names = (await readdir(project)).sort();
      const texts = await Promise.all(names.map((name) => readFile(join(project, name), 'utf8')));
      steps.push({ step: what, ...outcome, files: Object.fromEntries(names.map((name, at) => [name, texts[at]])) });
    };
    await deliver('first delivery', event);
    await deliver('the same event again', event);
    await deliver('the same id with other bytes: the error code', failed);
  } finally {
    await rm(base, { recursive: true, force: true });
  }
  return steps;
}

export async function localFileFiles(tools) {
  const cases = [];
  for (const [name, change] of items) {
    const item = { settings: at, event, ...change };
    const output = await deliverToStandIn(tools.oldPath, item);
    const input = { settings: item.settings, event: item.event };
    for (const key of ['files', 'fails', 'abort', 'stopDuring']) {
      if (change[key]) input[key] = change[key];
    }
    cases.push({ name, input: [input], output });
  }
  tools.file('local-file-deliveries.json', caseFile(from, [
    'Each case delivers one event with PINLER_ALERT_FILE_DIR as `settings` says, on a stand-in disk that holds `files` before',
    'and fails a step where `fails` says so. `calls` are the calls the module made to the disk, in order, with their modes;',
    '`files` what the disk holds after. Paths are as on Linux; the hidden names count up from 00000000-0000-4000-8000-000000000001.',
    '`stopDuring` stops the delivery while that step runs, as the deadline of the worker would.'], cases));
  const steps = await realDiskCase(tools.oldPath);
  tools.file('local-file-on-disk.json', caseFile(from, ['Three deliveries of the old module on the real disk of the machine that',
    'wrote this file, into a new folder: `files` lists every file of the project folder after each step, with its text.'],
  [{ name: 'deliver, deliver again, then the same id with other bytes', input: [{ events: [event, event, failed] }], output: steps }]));
  return { 'local-file-deliveries': cases.length, 'local-file-on-disk': 1 };
}
