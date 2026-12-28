// SPDX-License-Identifier: Apache-2.0
// How a local owner comes in: by the one-time launch address. Against a running server of the profile `desktop` the
// address comes from its program, `ever-pinler-server open --no-browser --json`, which finds the server by the data
// folder in `PINLER_DATA_DIR`. Against the stand-in it is the address of its scene `launch`.
import { execFileSync } from 'node:child_process';
import { expect, test as base } from './browser.ts';

/** The address of a running server of the profile `desktop`. Without it the tests run against the stand-in. */
const desktopServer = process.env.PINLER_DESKTOP_URL;

/** The address is as good as a password, so it is opened and never written down. */
function askForLaunchAddress(): string {
  const program = process.env.PINLER_SERVER_PROGRAM ?? 'ever-pinler-server';
  const answer = execFileSync(program, ['open', '--no-browser', '--json'], { encoding: 'utf8' });
  const { address } = JSON.parse(answer) as { address: string };
  return address;
}

interface Fixtures {
  /** Opens the launch address, as the owner does after the start of the installation. */
  launch: () => Promise<void>;
}

export const test = base.extend<Fixtures>({
  launch: async ({ page, openAs }, use) => {
    await use(async () => {
      if (desktopServer === undefined) {
        await openAs('launch', '/launch');
        return;
      }
      const address = askForLaunchAddress();
      expect(new URL(address).origin, 'the launch address belongs to PINLER_DESKTOP_URL').toBe(desktopServer);
      await page.goto(address);
    });
  },
});
export { expect };
