import path from 'node:path';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
const appDirectory = path.dirname(fileURLToPath(import.meta.url));
// The start page signs a browser in without a click, so no other site may show it inside a frame.
const startPageHeaders = [
  { key: 'X-Frame-Options', value: 'DENY' },
  { key: 'Content-Security-Policy', value: "frame-ancestors 'none'" }
];
export default {
  env: {
    NEXT_PUBLIC_PINLER_SOURCE_OFFER: existsSync(path.join(appDirectory, 'public/source/ever-pinler-source.tar.gz')) ? '1' : '0'
  },
  turbopack: { root: path.resolve(appDirectory, '../..') },
  poweredByHeader: false,
  async headers() {
    return [{ source: '/start', headers: startPageHeaders }];
  }
};
