// SPDX-License-Identifier: Apache-2.0
import { call } from '@ever-pinler/runtime-api-client';
import type { WorkspaceRole } from './boot.ts';

export interface Workspace {
  tenant: string;
  role: WorkspaceRole;
  ownerName: string | null;
  ownerEmail: string | null;
}

export interface WorkspaceChoice {
  userId: string;
  current: string;
  /** The person's own workspace comes first. */
  workspaces: Workspace[];
  /** True when the chosen workspace is gone and the server went back to the person's own. */
  cleared: boolean;
}

/** Whom a workspace is named after: their name, or their address without one. An operator's workspace has nobody. */
export function ownerOf({ ownerName, ownerEmail }: Pick<Workspace, 'ownerName' | 'ownerEmail'>): string | null {
  return ownerName?.trim() || ownerEmail;
}

export function readWorkspaces(signal?: AbortSignal): Promise<WorkspaceChoice> {
  return call<WorkspaceChoice>('/api/workspace', { signal });
}

export function chooseWorkspace(tenant: string): Promise<unknown> {
  return call('/api/workspace', { method: 'POST', body: { tenant } });
}
