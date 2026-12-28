// SPDX-License-Identifier: Apache-2.0
// One server under test with everything around it: an empty database, the stand-in for every outside service, and the
// controls for its time.
import { randomBytes } from 'node:crypto';
import type { startStandIn } from '../../../../tests/standin/src/server.mjs';
import { addresses, keys, type Place, workspaces } from './addresses.ts';
import { startOtherSites } from './other-sites.ts';
import { emptyDatabase, startProgram, webFolder } from './programs.ts';

export type StandIn = Awaited<ReturnType<typeof startStandIn>>;

export interface Pinler {
  /** Outside services and the sites of others. What they received and the mail they got are lists in it. */
  standIn: StandIn;
  /** Shows this time from now on. It stands there unless it runs. Without a time it is the one of the system. */
  setClock: (now: string | null, runs?: boolean) => Promise<void>;
  /** Moves the clock forward. */
  advance: (seconds: number) => Promise<void>;
  /** Runs what is due now. Gives how many pieces of work each part of the server did, and their names. */
  runDue: () => Promise<RanDue>;
  /** Starts the server again with these settings on top, on the same database. */
  restart: (settings: Settings) => Promise<void>;
  /** What the server has written since its last start. */
  log: () => string;
  close: () => Promise<void>;
}

export type Settings = Record<string, string>;

/** What a run of the due work did: a count and the names, `module/name`, for each part such as `tasks` and `jobs`. */
export interface RanDue {
  ran: Record<string, number>;
  names: Record<string, string[]>;
}

const secret = randomBytes(32).toString('base64url');

function accessKeys(): string {
  const named = Object.entries(keys).map(([name, key]) => [workspaces[name as keyof typeof keys], key]);
  return JSON.stringify(Object.fromEntries(named));
}

function usualSettings(place: Place): Settings {
  const { ports } = place;
  return {
    PINLER_WEB_PORT: String(ports.web),
    PINLER_API_PORT: String(ports.api),
    PINLER_MCP_PORT: String(ports.mcp),
    PINLER_PRIVATE_PORT: String(ports.private),
    PINLER_PUBLIC_URL: place.web,
    PINLER_WEB_DIR: webFolder,
    PINLER_API_KEYS: accessKeys(),
    PINLER_CREDENTIALS_SECRET: randomBytes(32).toString('base64url'),
    PINLER_TEST_CONTROLS_SECRET: secret,
  };
}

async function tell<T>(address: string, body: object): Promise<T> {
  const response = await fetch(address, {
    method: 'POST',
    headers: { authorization: `Bearer ${secret}`, 'content-type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`${address} answered ${response.status}: ${await response.text()}`);
  return (await response.json()) as T;
}

/** Starts a server. The settings come on top of the usual ones and may depend on where the stand-in is. */
export async function startPinler(
  more: (standIn: StandIn) => Settings = () => ({}),
  place: Place = addresses,
): Promise<Pinler> {
  const database = await emptyDatabase();
  const others = await startOtherSites();
  const { standIn } = others;
  const closeAround = async () => {
    await Promise.all([others.close(), database.close()]);
  };
  const ofDatabase = { DATABASE_URL: database.owner, PINLER_RUNTIME_DATABASE_URL: database.runtime };
  const settings = { ...usualSettings(place), ...ofDatabase, ...others.settings, ...more(standIn) };
  const start = () => startProgram(settings, `${place.private}/ready`);
  let server = await start().catch(async (error: unknown) => {
    await closeAround();
    throw error;
  });
  return {
    standIn,
    setClock: (now, runs = false) => tell(`${place.private}/set-clock`, { now, runs }),
    advance: (seconds) => tell(`${place.private}/advance`, { seconds }),
    runDue: () => tell<RanDue>(`${place.private}/run-due`, {}),
    restart: async (changed) => {
      await server.close();
      Object.assign(settings, changed);
      server = await start();
    },
    log: () => server.log(),
    close: async () => {
      await server.close();
      await closeAround();
    },
  };
}
