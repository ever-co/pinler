// SPDX-License-Identifier: Apache-2.0
// One delivery through an old channel module, with its outside calls answered by a stand-in, and what it did written down:
// the requests or the mail it made, the waits it asked for, and whether it delivered or with which sentence it failed.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { loadChannel, waitStandIn, webStandIn, wholeText, withBuiltins, withSettings } from './stand-ins.mjs';

const signalName = 'the signal of the delivery';

function controllerFor(abort) {
  const controller = new AbortController();
  if (abort === 'before') controller.abort(new Error('The deadline of the delivery passed.'));
  return controller;
}

function stopper(controller) {
  return () => {
    if (!controller.signal.aborted) controller.abort(new Error('The deadline of the delivery passed.'));
  };
}

async function outcomeOf(act) {
  try {
    await act();
    return { delivered: true };
  } catch (error) {
    return { error: wholeText(error.message) };
  }
}

// The same JSON the file shows: keys whose value is undefined are not there.
export function asWritten(event) {
  return JSON.parse(JSON.stringify(event));
}

// `slack` or `telegram`. `script`: { answers, abort: 'before' | 'during the first request' | 'during the wait' }.
export async function deliverOverWeb(oldPath, folder, settings, event, script = {}) {
  let sink;
  try {
    sink = await loadChannel(oldPath, folder, settings);
  } catch (error) {
    return { start: error.message };
  }
  const controller = controllerFor(script.abort);
  const abort = stopper(controller);
  const abortOn = script.abort === 'during the first request' ? 1 : undefined;
  const web = webStandIn(script.answers ?? [{ status: 200 }], { signal: controller.signal, abort, abortOn });
  const waits = [];
  const wait = waitStandIn(waits, script.abort === 'during the wait' ? abort : undefined);
  const realFetch = globalThis.fetch;
  globalThis.fetch = web.fetch;
  try {
    const outcome = await withSettings(settings, () => withBuiltins({ 'node:timers/promises': { setTimeout: wait } },
      () => outcomeOf(() => sink.deliver(asWritten(event), { signal: controller.signal }))));
    return { ...outcome, requests: web.requests, waits };
  } finally {
    globalThis.fetch = realFetch;
  }
}

function messageAsSent(message, signal) {
  const kept = { ...message };
  kept.signal = message.signal === signal ? signalName : 'another signal';
  return kept;
}

// The mail package as the old module imports it: its ESM build, whose default object the module asks for a transport.
export async function oldMailer(oldPath) {
  const folder = oldPath('packages/plugins/alert-email/node_modules/nodemailer');
  const { exports } = JSON.parse(await readFile(join(folder, 'package.json'), 'utf8'));
  return (await import(pathToFileURL(join(folder, exports['.'].import)).href)).default;
}

// `script`: { refuse: { code, responseCode, message }, abort: 'before' | 'while sending' | 'after sending', raw: boolean }.
export async function deliverByMail(oldPath, settings, event, script = {}) {
  let sink;
  try {
    sink = await loadChannel(oldPath, 'alert-email', settings);
  } catch (error) {
    return { start: error.message };
  }
  const nodemailer = await oldMailer(oldPath);
  const realCreate = nodemailer.createTransport;
  const controller = controllerFor(script.abort);
  const abort = stopper(controller);
  const transports = [];
  const composed = [];
  nodemailer.createTransport = (url, options) => {
    const transport = { url, options, messages: [], closed: false };
    transports.push(transport);
    return {
      async sendMail(message) {
        transport.messages.push(messageAsSent(message, controller.signal));
        if (script.raw) {
          const composer = realCreate({ streamTransport: true, buffer: true, newline: 'unix' });
          const info = await composer.sendMail(message);
          composed.push({ envelope: info.envelope, raw: info.message.toString() });
        }
        if (script.abort === 'while sending') {
          abort();
          throw new Error('Message sending aborted');
        }
        if (script.abort === 'after sending') abort();
        if (script.refuse) throw Object.assign(new Error(script.refuse.message ?? 'refused'), script.refuse);
        return { messageId: message.messageId };
      },
      close() {
        transport.closed = true;
      },
    };
  };
  try {
    const outcome = await withSettings(settings,
      () => outcomeOf(() => sink.deliver(asWritten(event), { signal: controller.signal })));
    const written = { ...outcome, transports };
    if (script.raw) written.composed = composed;
    return written;
  } finally {
    nodemailer.createTransport = realCreate;
  }
}
