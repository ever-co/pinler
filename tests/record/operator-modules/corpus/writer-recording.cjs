// SPDX-License-Identifier: Apache-2.0
// A writing model that writes down everything it receives and answers from a list, both in files of its temp folder
// (`RECORD_CASE_FOLDER`), so it works the same in another process. Its answers are made up; it calls nothing.
//
// `writer-answers.json` holds the answers still to give, one per call of `complete`:
// `{ "reply": { text, model, inputTokens, outputTokens } }`, `{ "throw": "sentence" }`, `{ "throwEmpty": true }`,
// `{ "throwValue": "text" }` or `{ "waitForAbort": true }`. `writer-calls.jsonl` gets one line per call.
const { appendFileSync, readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');

const notes = process.env.RECORD_NOTES_FILE;
if (notes) appendFileSync(notes, 'writer-recording.cjs\n');
const folder = process.env.RECORD_CASE_FOLDER;
const deadlineMark = Symbol.for('pinler.record.deadlineMs');

function credentialsOf(context) {
  const { credentials } = context;
  if (credentials === undefined) return { state: 'absent' };
  if (!Object.keys(credentials).length) return { state: 'empty' };
  return { state: 'saved', fields: credentials };
}

function note(entry) {
  appendFileSync(join(folder, 'writer-calls.jsonl'), JSON.stringify(entry) + '\n');
}

function signalOf(signal) {
  if (!signal) return null;
  return { aborted: signal.aborted, deadlineMs: signal[deadlineMark] ?? null };
}

function nextAnswer() {
  const file = join(folder, 'writer-answers.json');
  const answers = JSON.parse(readFileSync(file, 'utf8'));
  const answer = answers.shift();
  writeFileSync(file, JSON.stringify(answers));
  if (!answer) throw new Error('The recording writer was given no answer for this call.');
  return answer;
}

function untilAborted(signal) {
  return new Promise((_resolve, reject) => {
    signal.addEventListener('abort', () => {
      const reason = signal.reason;
      note({ call: 'aborted', reason: { name: reason?.name ?? null, message: reason?.message ?? String(reason) } });
      reject(reason);
    }, { once: true });
  });
}

module.exports = {
  version: 1,
  id: 'acme-recorder',
  name: 'Acme recorder',
  credentialFields: [
    { name: 'apiKey', label: 'API key', secret: true, required: true },
    { name: 'model', label: 'Model, acme-large when empty', secret: false },
  ],
  configured(context) {
    const credentials = credentialsOf(context);
    note({ call: 'configured', tenantId: context.tenantId ?? null, credentials });
    if (credentials.state === 'absent') return Boolean(process.env.ACME_RECORDER_KEY);
    return Boolean(context.credentials.apiKey);
  },
  async complete(request, context) {
    const { messages, maxTokens, schema, signal, ...rest } = request;
    note({ call: 'complete', tenantId: context.tenantId ?? null, credentials: credentialsOf(context),
      request: { messages, maxTokens, schema, signal: signalOf(signal), otherMembers: Object.keys(rest) } });
    const answer = nextAnswer();
    if (answer.reply) return answer.reply;
    if (answer.throw) throw new Error(answer.throw);
    if (answer.throwEmpty) throw new Error();
    if (answer.throwValue) throw answer.throwValue;
    return untilAborted(signal);
  },
};
