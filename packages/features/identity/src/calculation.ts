// SPDX-License-Identifier: Apache-2.0
// The small calculation before a workspace without an account is made. It costs a browser a moment, and a script that
// wants many workspaces real time.

const batch = 512;

function leadingZeroBits(bytes: Uint8Array): number {
  let bits = 0;
  for (const byte of bytes) {
    if (byte !== 0) return bits + Math.clz32(byte) - 24;
    bits += 8;
  }
  return bits;
}

async function zeroBitsOf(text: string): Promise<number> {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return leadingZeroBits(new Uint8Array(digest));
}

/** Looks for a text whose digest behind the challenge begins with as many zero bits as the server asks for. */
export async function solveChallenge(challenge: string, bits: number): Promise<string> {
  for (let start = 0; ; start += batch) {
    const candidates = Array.from({ length: batch }, (_, offset) => (start + offset).toString(36));
    const reached = await Promise.all(candidates.map((proof) => zeroBitsOf(`${challenge}:${proof}`)));
    const found = candidates[reached.findIndex((zeros) => zeros >= bits)];
    if (found !== undefined) return found;
  }
}
