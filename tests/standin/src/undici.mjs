// SPDX-License-Identifier: Apache-2.0
const real = await import(new URL(import.meta.url).searchParams.get('real'));

export const Agent = real.Agent;
export const Headers = real.Headers;
export const fetch = globalThis[Symbol.for('ever-pinler.standin.fetch')];
