// SPDX-License-Identifier: Apache-2.0
// Where the servers of a test answer. Playwright runs several test files side by side, and each of those lanes has its own
// server, so a file can name its addresses before the server is there.
import { randomBytes } from 'node:crypto';

const lane = Number(process.env.TEST_PARALLEL_INDEX ?? 0);
const firstPort = 24_600 + 10 * lane;

export interface Place {
  ports: { web: number; api: number; mcp: number; private: number };
  web: string;
  api: string;
  private: string;
}

function placeFrom(first: number): Place {
  const ports = { web: first, api: first + 1, mcp: first + 2, private: first + 3 };
  const at = (port: number) => `http://127.0.0.1:${port}`;
  return { ports, web: at(ports.web), api: at(ports.api), private: at(ports.private) };
}

/** The server every test of this lane shares. */
export const addresses = placeFrom(firstPort);

/** A server one test starts with settings of its own, beside the shared one. */
export const ownPlace = placeFrom(firstPort + 4);

const secret = () => randomBytes(32).toString('base64url');

/** One access key for each made-up workspace, new in every run. */
export const keys = {
  fixture: secret(),
  second: secret(),
  reports: secret(),
  agency: secret(),
  agencyClient: secret(),
  packs: secret(),
  google: secret(),
  keywords: secret(),
  assistant: secret(),
  market: secret(),
  mentions: secret(),
};

/** The workspace each key opens, as the tests of the old app called it. */
export const workspaces: Record<keyof typeof keys, string> = {
  fixture: 'test',
  second: 'separate',
  reports: 'reportstest',
  agency: 'agencytest',
  agencyClient: 'agencyclient',
  packs: 'packstest',
  google: 'googletest',
  keywords: 'keywords',
  assistant: 'siresearch',
  market: 'marketindex',
  mentions: 'mentions',
};
