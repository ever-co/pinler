// SPDX-License-Identifier: Apache-2.0
// Makes the clients again from their documents: pnpm --filter @ever-pinler/runtime-api-generator generate
import { fileURLToPath } from 'node:url';
import { clients, writeClient } from './client-folder.ts';

const root = fileURLToPath(new URL('../../../../', import.meta.url));

for (const client of clients) {
  const isWritten = await writeClient(root, client);
  if (isWritten) console.log(`${client.folder} is made from ${client.source}`);
  else console.log(`${client.source} does not exist yet, so ${client.folder} is left as it is`);
}
