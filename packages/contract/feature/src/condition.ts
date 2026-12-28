// SPDX-License-Identifier: Apache-2.0
import type { WorkspaceRole } from '@ever-pinler/runtime-web-client';

/** The person in front of the screen. */
export interface Viewer {
  /** `local` is the one owner of an installation on their own computer, who has no account. */
  credential: 'key' | 'account' | 'local';
  /** An access key stands for the workspace itself and counts as its owner. */
  role: WorkspaceRole;
  /** True for a person who works without an account. */
  visitor: boolean;
  /** The role of the demo session, where the installation offers one. */
  demoRole?: string;
}

/** For whom something is there. Everything named must hold. It is data, so the server applies the same rule. */
export interface Condition {
  credential?: Viewer['credential'];
  /** The least role. */
  role?: WorkspaceRole;
  visitor?: boolean;
  demo?: boolean;
}

const rank: Record<WorkspaceRole, number> = { viewer: 0, editor: 1, owner: 2 };

/** The role a person would need, when that alone keeps them out. */
export function missingRole(condition: Condition | undefined, viewer: Viewer): WorkspaceRole | undefined {
  if (!condition || allows(condition, viewer)) return undefined;
  const { role, ...others } = condition;
  return allows(others, viewer) ? role : undefined;
}

export function allows(condition: Condition | undefined, viewer: Viewer): boolean {
  if (!condition) return true;
  const { credential, role, visitor, demo } = condition;
  if (credential !== undefined && credential !== viewer.credential) return false;
  if (role !== undefined && rank[viewer.role] < rank[role]) return false;
  if (visitor !== undefined && visitor !== viewer.visitor) return false;
  const isDemo = viewer.demoRole !== undefined;
  return demo === undefined || demo === isDemo;
}

/** Whether this person may change the workspace, or only read it. */
export const mayChange = (viewer: Viewer) => allows({ role: 'editor' }, viewer);
