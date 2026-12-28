// SPDX-License-Identifier: Apache-2.0
import { ApiError } from '@ever-pinler/runtime-api-client';

/** What the server said about one field in the last refusal. */
export function problemOf(error: unknown, field: string): string | undefined {
  if (!(error instanceof ApiError)) return undefined;
  return error.problems.find(({ path }) => path === field)?.message;
}
