// SPDX-License-Identifier: Apache-2.0
// Calls the API of the reference app the way a customer's program does.
import { setTimeout as wait } from 'node:timers/promises';
import { addresses } from './settings.mjs';

const pollMs = 300;
const pollLimitMs = 120_000;

export function workspaceClient(key) {
  async function call(method, path, body, headers = {}) {
    const response = await fetch(addresses.api + '/v1/' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json', ...headers },
      body: body === undefined ? undefined : JSON.stringify(body) });
    const text = await response.text();
    if (!response.ok) throw new Error(method + ' ' + path + ' answered ' + response.status + ': ' + text);
    return text ? JSON.parse(text) : null;
  }

  async function until(path, done) {
    const limit = Date.now() + pollLimitMs;
    while (Date.now() < limit) {
      const value = await call('GET', path);
      if (done(value)) return value;
      await wait(pollMs);
    }
    throw new Error('GET ' + path + ' did not reach the expected state.');
  }

  return {
    get: (path) => call('GET', path),
    post: (path, body = {}) => call('POST', path, body),
    put: (path, body) => call('PUT', path, body),
    patch: (path, body) => call('PATCH', path, body),
    until,
    // `daysAgo` travels in the idempotency key. history.mjs reads it there and moves the run back in time.
    async run(project, name, { daysAgo = 0, ...request }) {
      const key = 'example:' + daysAgo + ':' + name;
      const queued = await call('POST', 'projects/' + project + '/runs', request, { 'idempotency-key': key });
      return until('projects/' + project + '/runs/' + queued.id, (run) => ['completed', 'failed'].includes(run.status));
    },
  };
}
