// SPDX-License-Identifier: Apache-2.0
// Audits that meet the real limits of the old audit (T518): the request limit of 125, on a made-up site whose pages
// each redirect twice, and the duration limit of 90 seconds, on a clock that moves 7 seconds at each reading so the run
// takes no real time. The old audit reads the pages under `record-hooks.mjs`.
import test from 'node:test';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const old = (path) => import(pathToFileURL(join(process.env.G22_OLD_CODE, path)).href);
const { pageAudit } = await old('packages/providers/dist/audit.js');

const context = { domain: 'audit.example.test', market: 'US', language: 'en' };
const page = (body, type = 'text/html') => ({ status: 200, body, headers: new Headers({ 'content-type': type }) });
const moved = (location) => ({ status: 302, body: '', headers: new Headers({ location }) });
const links = Array.from({ length: 60 }, (_, at) => '<a href="/p' + (at + 1) + '">Page ' + (at + 1) + '</a>').join('');
const home = '<title>Home</title><h1>Made-up shop</h1>' + links;

async function site(url) {
  if (url.pathname === '/robots.txt') return page('User-agent: *\nAllow: /', 'text/plain');
  if (url.pathname === '/sitemap.xml') return { status: 404, body: '', headers: new Headers() };
  if (url.pathname === '/') return page(home);
  const hop = /^\/p(\d+)(\/b|\/c)?$/.exec(url.pathname);
  if (hop && !hop[2]) return moved('/p' + hop[1] + '/b');
  if (hop && hop[2] === '/b') return moved('/p' + hop[1] + '/c');
  return page('<title>Page ' + url.pathname + '</title><h1>Made-up page</h1><a href="/">Home</a>');
}

test('an audit that meets the request limit', async () => {
  await pageAudit.run('audit', { maxPages: 50 }, context, site);
});

test('an audit that meets the duration limit', async () => {
  const real = performance.now;
  let moment = 0;
  performance.now = () => {
    moment += 7000;
    return moment;
  };
  try {
    await pageAudit.run('audit', { maxPages: 50 }, context, site);
  } finally {
    performance.now = real;
  }
});
