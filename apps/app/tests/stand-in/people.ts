// SPDX-License-Identifier: Apache-2.0
// The people of a workspace and joining one, in the words of the server. The link of the tests is `openInvitation`;
// `ownInvitation` leads to a workspace the person is in already, `lostInvitation` fails once without words, and any
// other is spent.
import type { Boot, WorkspaceChoice, WorkspaceRole } from '@ever-pinler/runtime-web-client';

type Answer = { status: number; value: unknown };

const letters = (letter: string) => letter.repeat(43);
export const openInvitation = letters('o');
export const ownInvitation = letters('w');
export const lostInvitation = letters('l');
/** Whoever joins with it joins, and never gets the first answer. */
export const unansweredInvitation = letters('u');
/** Made by Tom, whom Mara made an owner of her workspace. */
export const coOwnerInvitation = letters('c');
export const spentInvitation = letters('s');

/** The person of the account scenes. */
export const ines = { tenant: 'user:own', role: 'owner' as WorkspaceRole, ownerName: 'Ines Roth', ownerEmail: 'ines@example.com' };

interface Person {
  userId: string;
  name: string;
  email: string;
  role: WorkspaceRole;
  joinedAt: string | null;
  removable: boolean;
}

interface Invitation {
  id: string;
  role: WorkspaceRole;
  status: 'pending' | 'accepted' | 'revoked' | 'expired';
  createdAt: string;
  expiresAt: string;
  acceptedAt: string | null;
  invitedBy: Named | null;
  acceptedBy: Named | null;
}

interface Named {
  name: string;
  email: string;
}

export interface PeopleState {
  /** Who works in the open workspace. */
  team: Person[];
  invitations: Invitation[];
  /** The invitations that were read once and answered nothing. */
  lost: string[];
  /** The invitations this person used. */
  used: string[];
  /** Who joins with an open invitation at the moment an owner revokes it. */
  joinsMeanwhile?: Person;
}

const day = 24 * 60 * 60 * 1000;
const self: Person = { userId: 'ines', name: 'Ines Roth', email: 'ines@example.com', role: 'owner', joinedAt: null, removable: false };
const tom: Person = {
  userId: 'tom',
  name: 'Tom Becker',
  email: 'tom@example.com',
  role: 'viewer',
  joinedAt: '2026-11-03T08:15:00Z',
  removable: true,
};
const named = ({ name, email }: Person): Named => ({ name, email });
const nameless: Person = { ...tom, userId: 'kim', name: '', email: 'kim@example.com', role: 'editor', joinedAt: '2026-11-05T14:40:00Z' };

export const createPeople = (): PeopleState => ({ team: [self], invitations: [], lost: [], used: [] });

const sent = (place: number, role: WorkspaceRole, status: Invitation['status'], acceptedAt: string | null = null): Invitation => ({
  id: `00000000-0000-4000-8000-00000000010${place}`,
  role,
  status,
  createdAt: '2026-11-02T09:30:00Z',
  expiresAt: '2036-11-09T09:30:00Z',
  acceptedAt,
  invitedBy: named(self),
  acceptedBy: acceptedAt === null ? null : named(tom),
});

/** A workspace with two more people, and an invitation in each state. */
export const createTeam = (): PeopleState => ({
  ...createPeople(),
  team: [self, tom, nameless],
  invitations: [
    sent(1, 'owner', 'pending'),
    sent(2, 'viewer', 'accepted', '2026-11-03T08:15:00Z'),
    sent(3, 'editor', 'revoked'),
    { ...sent(4, 'editor', 'expired'), createdAt: '2026-10-01T09:30:00Z', expiresAt: '2026-10-08T09:30:00Z' },
  ],
});

/** The same workspace, where somebody uses the open link after the page was read. */
export const createTeamSomebodyJoins = (): PeopleState => ({
  ...createTeam(),
  joinsMeanwhile: { ...tom, userId: 'uma', name: 'Uma Hart', email: 'uma@example.com', role: 'owner', joinedAt: '2026-11-06T10:00:00Z' },
});

/** The workspace of somebody else, where the person of the account scenes has this role. */
export const createTeamOfMara = (role: WorkspaceRole = 'viewer'): PeopleState => ({
  ...createPeople(),
  team: [
    { ...self, userId: 'mara', name: 'Mara Lind', email: 'mara@example.com' },
    { ...self, role, joinedAt: '2026-11-03T08:15:00Z', removable: true },
  ],
});

const refusal = (status: number, code: string, message: string): Answer => ({ status, value: { status, code, message } });
const ok = (value: unknown, status = 200): Answer => ({ status, value });

const mara = { tenant: 'user:mara', role: 'viewer' as WorkspaceRole, ownerName: 'Mara Lind', ownerEmail: 'mara@example.com' };
const spent = 'This invitation link is no longer valid. Ask the person who sent it for a new one.';

export const isInvitationAddress = (path: string) => path.startsWith('/api/v1/invitations/');

/** Answers one of the two calls of an invitation link. */
export function answerInvitation(
  state: { people: PeopleState; boot: Boot; workspaces?: WorkspaceChoice },
  path: string,
  { token = '' }: { token?: string },
): Answer {
  const { people, boot } = state;
  if (boot.session !== 'account' || boot.visitor) return refusal(403, 'forbidden', 'Sign in with your verified account.');
  if (token === lostInvitation && !people.lost.includes(token)) {
    people.lost.push(token);
    return { status: 503, value: undefined };
  }
  const { tenant, role, ownerName, ownerEmail } = mara;
  // Only the person of the scene uses a link here, and whoever used it is answered the same again.
  if (people.used.includes(token) && path.endsWith('/accept')) return ok({ tenant, role });
  const known = [openInvitation, ownInvitation, lostInvitation, coOwnerInvitation, unansweredInvitation];
  if (!known.includes(token) || people.used.includes(token)) return refusal(404, 'not_found', spent);
  if (path.endsWith('/preview')) {
    const invitedBy = token === coOwnerInvitation ? named(tom) : { name: ownerName, email: ownerEmail };
    const joiningAs = named(self);
    return ok({ tenant, role, expiresAt: '2036-12-31T10:00:00Z', invitedBy, ownerName, ownerEmail, joiningAs });
  }
  if (token === ownInvitation) return refusal(409, 'conflict', 'You are already a member of this workspace.');
  people.used.push(token);
  state.workspaces = { userId: 'ines', current: ines.tenant, cleared: false, workspaces: [ines, mara] };
  if (token === unansweredInvitation) return { status: 503, value: undefined };
  return ok({ tenant, role });
}

const membersPath = '/api/v1/workspace/members';
const invitationsPath = '/api/v1/workspace/invitations';
const forOwners = refusal(403, 'owner_required', 'Only an owner of this workspace can manage its members.');

export const isTeamAddress = (path: string) => path.startsWith(membersPath) || path.startsWith(invitationsPath);

function invite(people: PeopleState, role: WorkspaceRole): Answer {
  const now = Date.now();
  const invitation: Invitation = {
    ...sent(people.invitations.length + 1, role, 'pending'),
    createdAt: new Date(now).toISOString(),
    expiresAt: new Date(now + 7 * day).toISOString(),
  };
  people.invitations.unshift(invitation);
  return ok({ invitation, token: openInvitation }, 201);
}

function revoke(people: PeopleState, id: string): Answer {
  const invitation = people.invitations.find((entry) => entry.id === id);
  if (!invitation) return refusal(404, 'not_found', 'This invitation was not found.');
  if (invitation.status === 'pending' && people.joinsMeanwhile) {
    const { joinedAt } = people.joinsMeanwhile;
    Object.assign(invitation, { status: 'accepted', acceptedAt: joinedAt, acceptedBy: named(people.joinsMeanwhile) });
    people.team.push(people.joinsMeanwhile);
  } else if (invitation.status === 'pending') invitation.status = 'revoked';
  return ok(invitation);
}

interface Team {
  people: PeopleState;
  boot: Boot;
  workspaces?: WorkspaceChoice;
}

/** The person of the scene has another role now, which the frame and the list of workspaces say too. */
function lowerSelf({ boot, workspaces }: Team, role: WorkspaceRole) {
  boot.member = { role };
  const open = workspaces?.workspaces.find(({ tenant }) => tenant === workspaces.current);
  if (open) open.role = role;
}

/** Answers one call of the team page. */
export function answerTeam(state: Team, method: string, path: string, body: { role?: WorkspaceRole }): Answer {
  const { people, boot } = state;
  const id = path.split('/').at(-1) ?? '';
  if (method === 'GET' && path === membersPath) return ok(people.team);
  const isOwner = boot.member?.role === 'owner';
  const isLeaving = method === 'DELETE' && path === `${membersPath}/ines`;
  if (!isOwner && !isLeaving) return forOwners;
  if (path === invitationsPath) return method === 'GET' ? ok(people.invitations) : invite(people, body.role ?? 'viewer');
  if (path.startsWith(invitationsPath)) return revoke(people, id);
  const person = people.team.find(({ userId }) => userId === id);
  if (!person?.removable) return refusal(404, 'not_found', 'This person is not a member of this workspace.');
  if (method === 'PATCH') {
    person.role = body.role ?? person.role;
    if (id === 'ines') lowerSelf(state, person.role);
  } else people.team = people.team.filter((entry) => entry !== person);
  return ok(person);
}
