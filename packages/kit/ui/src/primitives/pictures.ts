// SPDX-License-Identifier: Apache-2.0
// For tests. The library moves the focus after the next pictures, and an engine on a loaded machine can take seconds to
// draw one. So these tests count pictures and not time.

export async function drawPictures(count: number): Promise<void> {
  for (let drawn = 0; drawn < count; drawn += 1) {
    await new Promise((resolve) => requestAnimationFrame(resolve));
  }
}

/** Repeats the check after each picture until it holds. After thirty pictures it fails with what the check says. */
export async function untilDrawn(check: () => void): Promise<void> {
  for (let drawn = 0; drawn < 30; drawn += 1) {
    try {
      return check();
    } catch {
      await drawPictures(1);
    }
  }
  check();
}
