// SPDX-License-Identifier: Apache-2.0
import type { ProjectOwnership } from '@ever-pinler/runtime-api-client/api';
import { inEnglish } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

const day = (moment: string) => inEnglish.moment(moment, { dateStyle: 'medium' });

/** Where the proof of a site stands, in one sentence. */
export function ownershipSummary({ domain, verified, method, verifiedAt, checkedAt }: ProjectOwnership): string {
  if (verified && verifiedAt) {
    const proof = text(method === 'dns' ? 'byRecord' : 'byTag');
    return text('proven', { domain, proof, day: day(verifiedAt) });
  }
  if (checkedAt) return text('foundNeither', { day: day(checkedAt) });
  return text('proveIt', { domain });
}

/** What the last check says about a proof it could not look at. None: it looked, or nothing is proven. */
export function notLooked({ verified, checkedAt, lastSeenAt }: ProjectOwnership): string | null {
  if (!verified || !checkedAt || !lastSeenAt || lastSeenAt === checkedAt) return null;
  return text('notLooked', { day: day(checkedAt), seen: day(lastSeenAt) });
}
