// SPDX-License-Identifier: Apache-2.0
import { sharedKeys } from '@ever-pinler/contract-feature';
import { useCache } from '@ever-pinler/runtime-data';
import { createEffect, createSignal, onCleanup } from 'solid-js';
import { useSession } from '../session.tsx';

const firstWait = 500;
const longestWait = 10_000;
const pause = (time: number) => new Promise((resolve) => setTimeout(resolve, time));

/**
 * Whether the work a person did without an account is still on its way into their workspace. The server moves it in the
 * background after the sign-in, so an empty list of projects says nothing until then. This asks the server again, less
 * often the longer it takes, and reads the projects before it says that the work is there.
 */
export function createArrival(): () => boolean {
  const session = useSession();
  const cache = useCache();
  const isExpected = () => session.boot().movingIn === true;
  const [isFollowed, setFollowed] = createSignal(false);
  let isGone = false;
  onCleanup(() => {
    isGone = true;
  });

  async function follow() {
    setFollowed(true);
    for (let wait = firstWait; isExpected(); wait = Math.min(wait * 1.5, longestWait)) {
      await pause(wait);
      if (isGone) return;
      // While the server cannot be asked, the work counts as on its way.
      await session.refresh().catch(() => undefined);
    }
    await cache.invalidate([sharedKeys.projects]);
    if (!isGone) setFollowed(false);
  }
  createEffect(isExpected, (expected) => {
    if (expected && !isFollowed()) void follow();
  });
  return () => isExpected() || isFollowed();
}
