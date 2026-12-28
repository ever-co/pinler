// SPDX-License-Identifier: Apache-2.0
import { callApi, readAll } from './call.ts';

/** A site under study. */
export interface Project {
  id: string;
  name: string;
  domain: string;
  market: string;
  language: string;
}

export type NewProject = Omit<Project, 'id'>;

export function listProjects(signal?: AbortSignal): Promise<Project[]> {
  return readAll(({ limit, offset }) => callApi<Project[]>(`projects?limit=${limit}&offset=${offset}`, { signal }));
}

export function createProject(project: NewProject): Promise<Project> {
  return callApi<Project>('projects', { method: 'POST', body: project });
}
