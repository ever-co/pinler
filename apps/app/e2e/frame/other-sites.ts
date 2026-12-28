// SPDX-License-Identifier: Apache-2.0
// The sites of others. Whatever the server under test reads at https://<name>.example.com, .net or .org comes from the
// stand-in, so nothing it asks for leaves this computer. A test says what a page answers with
// `pinler.standIn.book.add({ exchanges: [...] }, '.')`, and a page nobody described answers 501.
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startStandIn } from '../../../../tests/standin/src/server.mjs';
import { certificateFor } from './programs.ts';

/** Every site with one name before these domains, and the domains themselves. */
const names = ['example.com', 'example.net', 'example.org'].flatMap((domain) => [domain, `*.${domain}`]);

/** Two pages that can be read at every site: an article that compares products, and the contact page it links. */
const pages = fileURLToPath(new URL('../../../../tests/standin/suppliers/pages.exchanges.json', import.meta.url));

/** The stand-in, and the settings that lead the server to it. It trusts the certificate as it would one of a company. */
export async function startOtherSites() {
  const { authority, certificate, key } = await certificateFor(names);
  const folder = await mkdtemp(join(tmpdir(), 'pinler-sites-'));
  const trusted = join(folder, 'authority.pem');
  await writeFile(trusted, authority);
  const standIn = await startStandIn({ files: [pages], secure: { key, cert: certificate } });
  const { host } = new URL(standIn.secureOrigin ?? '');
  const settings = {
    PINLER_EXTRA_CA_CERTS: trusted,
    PINLER_TEST_HOSTS: names.map((name) => `${name}=${host}`).join(','),
  };
  const close = async () => {
    await standIn.close();
    await rm(folder, { recursive: true, force: true });
  };
  return { standIn, settings, close };
}
