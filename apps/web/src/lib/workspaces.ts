export type WorkspaceRole = 'owner' | 'editor' | 'viewer';
export type WorkspaceChoice = { tenant: string; role: WorkspaceRole; ownerName: string | null; ownerEmail: string | null };
export type WorkspaceView = { userId: string; current: string; workspaces: WorkspaceChoice[]; cleared: boolean };
export type WorkspaceMember = {
  userId: string;
  name: string;
  email: string;
  role: WorkspaceRole;
  joinedAt: string | null;
  removable: boolean;
};
export type InvitationStatus = 'pending' | 'accepted' | 'revoked' | 'expired';
export type WorkspaceInvitation = {
  id: string;
  role: WorkspaceRole;
  status: InvitationStatus;
  createdAt: string;
  expiresAt: string;
  acceptedAt: string | null;
};
export type InvitationPreview = {
  tenant: string;
  role: WorkspaceRole;
  expiresAt: string;
  invitedBy: { name: string; email: string } | null;
  ownerName: string | null;
  ownerEmail: string | null;
};

export const roleLabels: Record<WorkspaceRole, string> = { owner: 'Owner', editor: 'Editor', viewer: 'Viewer' };
export const roleSummaries: Record<WorkspaceRole, string> = {
  viewer: 'Reads projects, research and content. Changes nothing.',
  editor: 'Changes everything in the workspace except its people, provider keys and connected accounts.',
  owner: 'Also invites and removes people and manages provider keys and connected accounts.'
};
export const invitationPath = '/join';

function ownerLabel(choice: WorkspaceChoice) {
  const name = choice.ownerName?.trim();
  if (name) return name;
  return choice.ownerEmail;
}

// The person's own workspace comes first in the list the API returns.
export function workspaceLabel(choice: WorkspaceChoice, own: boolean) {
  if (own) return 'Your workspace';
  const owner = ownerLabel(choice);
  if (owner) return owner + '’s workspace';
  return choice.tenant;
}

export function peopleHeading(choice: WorkspaceChoice, own: boolean) {
  if (own) return 'People in your workspace';
  return 'People in ' + workspaceLabel(choice, false);
}

export function personLabel(member: Pick<WorkspaceMember, 'name' | 'email'>) {
  const name = member.name.trim();
  if (name) return name;
  return member.email;
}

export function invitationLink(origin: string, token: string) {
  return origin + invitationPath + '#' + token;
}

// Reads the token from the part of the address the browser never sends, so it stays out of request logs.
export function invitationToken(hash: string) {
  const token = hash.replace(/^#/, '');
  if (/^[A-Za-z0-9_-]{43}$/.test(token)) return token;
  return null;
}
