// SPDX-License-Identifier: Apache-2.0
// How a workspace, its people and their roles are named, for the page of the team and for an invitation.
import { ownerOf, type Workspace, type WorkspaceRole } from '@ever-pinler/runtime-web-client';
import { text } from './texts/texts.ts';

const names = { owner: 'roleOwner', editor: 'roleEditor', viewer: 'roleViewer' } as const;
const summaries = { owner: 'ownerDoes', editor: 'editorDoes', viewer: 'viewerDoes' } as const;

export const roleName = (role: WorkspaceRole): string => text(names[role]);

/** The name in the middle of a sentence. */
export const roleInSentence = (role: WorkspaceRole): string => roleName(role).toLowerCase();

/** What the role may do. */
export const roleSummary = (role: WorkspaceRole): string => text(summaries[role]);

/** The name of a person, or their address without one. */
export function personName({ name, email }: { name: string; email: string }): string {
  return name.trim() || email;
}

/** The workspace of somebody else, named after its owner. One an operator set up has its own name. */
export function workspaceName(workspace: Pick<Workspace, 'tenant' | 'ownerName' | 'ownerEmail'>): string {
  const owner = ownerOf(workspace);
  if (!owner) return workspace.tenant;
  return text('ownersWorkspace', { owner });
}

/** The heading above the people of a workspace. The first in the list of the server is the person's own. */
export function peopleHeading(workspace: Parameters<typeof workspaceName>[0], isOwn: boolean): string {
  if (isOwn) return text('yourPeople');
  return text('peopleOf', { workspace: workspaceName(workspace) });
}
