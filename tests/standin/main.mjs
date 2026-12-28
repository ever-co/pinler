// SPDX-License-Identifier: Apache-2.0
// node tests/standin/main.mjs --port 24313 --mail-port 24325 <exchange file or folder>...
import { parseArgs } from 'node:util';
import { startStandIn } from './src/server.mjs';

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: { port: { type: 'string', default: '0' }, 'mail-port': { type: 'string', default: '0' } },
});
const standIn = await startStandIn({ port: Number(values.port), mailPort: Number(values['mail-port']), files: positionals });
console.info('Stand-in listening on ' + standIn.origin + ', mail on ' + standIn.mailUrl);
