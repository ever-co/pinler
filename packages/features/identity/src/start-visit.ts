// SPDX-License-Identifier: Apache-2.0
// Opening a workspace without an account, and where the request of the start page goes in it.
import { ApiError, createProject, listProjects, type Project } from '@ever-pinler/runtime-api-client';
import { keepRequest, siteInRequest } from '@ever-pinler/runtime-start-request';
import { accountCall, SignInError } from '@ever-pinler/runtime-web-client';
import { solveChallenge } from './calculation.ts';

/** What the page is doing, in this order. */
export type Step = 'checking' | 'creating' | 'project' | 'opening';

/** This installation opens workspaces for accounts only. */
export class StartIsOff extends Error {}

const refusesTheProject = [400, 403];
const newProject = '/projects/new';

async function askTheDoor<Answer>(solved?: { challenge: string; proof: string }): Promise<Answer> {
  try {
    return await accountCall<Answer>('anonymous', solved);
  } catch (cause) {
    if (cause instanceof SignInError && cause.status === 404) throw new StartIsOff();
    throw cause;
  }
}

/** Whether a person may start here without an account. A server that cannot be asked offers nothing. */
export async function startIsOffered(): Promise<boolean> {
  try {
    await askTheDoor();
    return true;
  } catch {
    return false;
  }
}

/** Gives this browser a workspace of its own. A browser that has a session keeps it. */
export async function startVisit(onStep: (step: Step) => void): Promise<void> {
  const { challenge, bits } = await askTheDoor<{ challenge: string; bits: number }>();
  const proof = await solveChallenge(challenge, bits);
  onStep('creating');
  await askTheDoor({ challenge, proof });
}

async function projectOf(site: string, mayCreate: boolean): Promise<Project | undefined> {
  const projects = await listProjects();
  const known = projects.find((project) => project.domain === site);
  if (known || !mayCreate) return known;
  return createProject({ name: site, domain: site, market: 'US', language: 'en' });
}

/** The project for the request, or none when the server refuses it, for a name that is no site or one too many. */
async function projectUnlessRefused(site: string, mayCreate: boolean): Promise<Project | undefined> {
  try {
    return await projectOf(site, mayCreate);
  } catch (cause) {
    if (cause instanceof ApiError && refusesTheProject.includes(cause.status)) return undefined;
    throw cause;
  }
}

/**
 * The address to open next: Ever SI of the site the request names, or the form of a new project with the request in it.
 * Anyone can send a link, so only a workspace made for the request (`madeForIt`) gets a project from it, and only there
 * is it asked at once.
 */
export async function destinationOf(request: string | null, madeForIt: boolean): Promise<string> {
  if (!request) return '/';
  const site = siteInRequest(request);
  const project = site ? await projectUnlessRefused(site, madeForIt) : undefined;
  if (!project) {
    keepRequest({ text: request });
    return newProject;
  }
  keepRequest({ text: request, projectId: project.id, waits: !madeForIt });
  return `/projects/${encodeURIComponent(project.id)}/si`;
}
