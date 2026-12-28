// SPDX-License-Identifier: Apache-2.0
// The proof that a site belongs to a workspace: the first check finds nothing there, the second finds the record, and at
// the third the name servers do not answer.
import type { Project } from '@ever-pinler/runtime-api-client';
import type { ProjectOwnership } from '@ever-pinler/runtime-api-client/api';
import type { Boot } from '@ever-pinler/runtime-web-client';

/** How often each project was checked. */
export type OwnershipState = Record<string, number>;

const path = /^\/api\/v1\/projects\/([^/]+)\/ownership(\/check)?$/;
const token = 'T0kenOfTwentyFourSigns00';
const checkedAt = '2026-12-20T09:00:00.000Z';
const laterAt = '2026-12-23T09:00:00.000Z';

export const isOwnershipAddress = (pathname: string) => path.test(pathname);

function proofOf({ domain }: Project, checks: number): ProjectOwnership {
  const value = `pinler-site-verification=${token}`;
  const missed = [
    `The TXT records of ${domain} do not include ${value} yet. DNS changes can take an hour.`,
    `https://${domain}/ has no pinler-site-verification meta tag with this project's token.`,
  ];
  const silence = [`DNS did not answer for ${domain}. Try again in a few minutes.`];
  const isProven = checks > 1;
  return {
    domain,
    token,
    record: { type: 'TXT', host: domain, value },
    metaTag: `<meta name="pinler-site-verification" content="${token}">`,
    verified: isProven,
    method: isProven ? 'dns' : null,
    verifiedAt: isProven ? checkedAt : null,
    checkedAt: [null, checkedAt, checkedAt, laterAt][Math.min(checks, 3)] ?? null,
    lastSeenAt: isProven ? checkedAt : null,
    problems: [[], missed, [], silence][Math.min(checks, 3)] ?? [],
  };
}

export function answerOwnership(state: OwnershipState, boot: Boot, projects: readonly Project[], method: string, pathname: string) {
  const [, id = '', check] = path.exec(pathname) ?? [];
  const project = projects.find((one) => one.id === id);
  if (!project) return { status: 404, value: { status: 404, code: 'not_found', message: 'Project was not found.' } };
  if (!check || method !== 'POST') return { status: 200, value: proofOf(project, state[id] ?? 0) };
  if (boot.demo) {
    const message = 'The demo does not read outside sites. Open your own workspace to read this page.';
    return { status: 403, value: { status: 403, code: 'DEMO_UNAVAILABLE', message } };
  }
  const checks = (state[id] ?? 0) + 1;
  state[id] = checks;
  return { status: 200, value: proofOf(project, checks) };
}
