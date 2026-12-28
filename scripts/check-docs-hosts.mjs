// SPDX-License-Identifier: Apache-2.0
// Asks a running docs server, by the name of each host, what search engines may keep. The released docs are open to
// them. The two hosts that show the docs before a release are not: `robots.txt` and a header on every answer say so.
// Every host serves the pages themselves.
//
//   docker run --rm -p 8080:8080 ever-pinler-docs
//   node scripts/check-docs-hosts.mjs http://127.0.0.1:8080
import { request } from 'node:http';

const RELEASED = ['docs.pinler.com', 'localhost'];
const PREVIEWS = ['docs-dev.pinler.com', 'docs-stage.pinler.com', 'DOCS-DEV.pinler.com', 'docs-stage.pinler.com:443'];
const SAFETY = { 'x-content-type-options': 'nosniff', 'referrer-policy': 'strict-origin-when-cross-origin' };

/** `fetch` does not let a caller name the host, so this asks with the plain client. */
function ask(server, path, host) {
  return new Promise((done, failed) => {
    const question = request(new URL(path, server), { headers: { host } }, (answer) => {
      let text = '';
      answer.setEncoding('utf8');
      answer.on('data', (part) => (text += part));
      answer.on('end', () => done({ status: answer.statusCode, headers: answer.headers, text }));
    });
    question.on('error', failed);
    question.end();
  });
}

const lines = (text) => text.split(/\r?\n/).filter(Boolean);
const headersMissing = ({ headers }) => Object.entries(SAFETY).filter(([name, value]) => headers[name] !== value);

async function problemsOf(server, host, isPreview) {
  const problems = [];
  const robots = await ask(server, '/robots.txt', host);
  const rules = lines(robots.text);
  const closed = rules.includes('Disallow: /') && !rules.some((line) => /^(Allow|Sitemap):/.test(line));
  const open = rules.includes('Allow: /') && rules.includes('Sitemap: https://docs.pinler.com/sitemap.xml');
  if (robots.status !== 200) problems.push(`robots.txt answers ${robots.status}`);
  if (isPreview && !closed) problems.push('robots.txt lets search engines in');
  if (!isPreview && !open) problems.push('robots.txt keeps search engines out');
  if (!/^text\/plain/.test(robots.headers['content-type'] ?? '')) problems.push('robots.txt is no plain text');
  const page = await ask(server, '/first-project/', host);
  const lost = await ask(server, '/no-such-page/', host);
  if (page.status !== 200) problems.push(`a page answers ${page.status}`);
  if (lost.status !== 404) problems.push(`an address without a page answers ${lost.status}`);
  for (const [what, answer] of Object.entries({ 'robots.txt': robots, 'a page': page, 'a missing page': lost })) {
    for (const [name] of headersMissing(answer)) problems.push(`${what} comes without ${name}`);
    const tag = answer.headers['x-robots-tag'];
    if (isPreview && !/\bnoindex\b/.test(tag ?? '')) problems.push(`${what} may be kept by search engines`);
    if (!isPreview && tag !== undefined) problems.push(`${what} is closed to search engines by a header`);
  }
  return problems.map((problem) => `${host}: ${problem}`);
}

const [server] = process.argv.slice(2);
if (!server) {
  console.error('Give the address of a running docs server, such as http://127.0.0.1:8080');
  process.exit(2);
}
const hosts = [...RELEASED.map((host) => [host, false]), ...PREVIEWS.map((host) => [host, true])];
const problems = (await Promise.all(hosts.map(([host, isPreview]) => problemsOf(server, host, isPreview)))).flat();
for (const problem of problems) console.error(`check-docs-hosts: ${problem}`);
if (problems.length === 0) console.log(`check-docs-hosts: ${hosts.length} host names tell search engines the right thing`);
process.exitCode = problems.length === 0 ? 0 : 1;
