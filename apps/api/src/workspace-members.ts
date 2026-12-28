import { ForbiddenException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, eq, inArray } from 'drizzle-orm';
import { authUser, workspaceMembers, type WorkspaceRole } from './auth-schema.js';
import { ResearchDatabase } from './database.js';
import type { WorkspacePerson } from './access.js';

// The web session names the workspace a person chose with this header. Without it, they work in their own.
export const workspaceHeader = 'x-pinler-workspace';
const workspaceName = /^(user:[A-Za-z0-9-]{16,64}|[a-z0-9][a-z0-9-]{0,79})$/;
const personalPrefix = 'user:';

export function isWorkspaceName(value: string) {
  return workspaceName.test(value);
}

export function signedInPerson(person: WorkspacePerson | undefined) {
  if (!person) throw new ForbiddenException('Sign in to manage the members of a workspace.');
  return person;
}

export function workspaceOwner(person: WorkspacePerson | undefined) {
  const signedIn = signedInPerson(person);
  if (signedIn.role !== 'owner') throw new ForbiddenException('Only an owner of this workspace can manage its members.');
  return signedIn;
}

function personalOwnerId(tenant: string) {
  if (!tenant.startsWith(personalPrefix)) return null;
  return tenant.slice(personalPrefix.length);
}

export type WorkspaceView = { tenant: string; role: WorkspaceRole; ownerName: string | null; ownerEmail: string | null };
export type MemberView = { userId: string; name: string; email: string; role: WorkspaceRole; joinedAt: string | null; removable: boolean };

@Injectable()
export class WorkspaceMembers {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase) {}

  async role(userId: string, tenant: string): Promise<WorkspaceRole | null> {
    const [row] = await this.storage.db.select({ role: workspaceMembers.role }).from(workspaceMembers)
      .where(and(eq(workspaceMembers.tenant, tenant), eq(workspaceMembers.userId, userId)));
    return row?.role ?? null;
  }

  // The person's own workspace first, then the ones they joined, oldest first.
  async workspaces(person: WorkspacePerson): Promise<WorkspaceView[]> {
    const joined = await this.storage.db.select({ tenant: workspaceMembers.tenant, role: workspaceMembers.role })
      .from(workspaceMembers).where(eq(workspaceMembers.userId, person.userId))
      .orderBy(asc(workspaceMembers.createdAt), asc(workspaceMembers.tenant));
    const others = joined.filter(row => row.tenant !== person.ownTenant);
    const all = [{ tenant: person.ownTenant, role: 'owner' as const }, ...others];
    const owners = await this.personalOwners(all.map(row => row.tenant));
    return all.map(row => {
      const owner = owners.get(row.tenant);
      return { tenant: row.tenant, role: row.role, ownerName: owner?.name ?? null, ownerEmail: owner?.email ?? null };
    });
  }

  async members(tenant: string): Promise<MemberView[]> {
    const rows = await this.storage.db.select({ userId: workspaceMembers.userId, role: workspaceMembers.role,
      createdAt: workspaceMembers.createdAt, name: authUser.name, email: authUser.email })
      .from(workspaceMembers).innerJoin(authUser, eq(authUser.id, workspaceMembers.userId))
      .where(eq(workspaceMembers.tenant, tenant)).orderBy(asc(workspaceMembers.createdAt), asc(workspaceMembers.userId));
    const joined: MemberView[] = rows.map(row => ({ userId: row.userId, name: row.name, email: row.email, role: row.role,
      joinedAt: row.createdAt.toISOString(), removable: true }));
    const owner = (await this.personalOwners([tenant])).get(tenant);
    if (!owner) return joined;
    const others = joined.filter(row => row.userId !== owner.id);
    return [{ userId: owner.id, name: owner.name, email: owner.email, role: 'owner', joinedAt: null, removable: false }, ...others];
  }

  async changeRole(person: WorkspacePerson | undefined, tenant: string, userId: string, role: WorkspaceRole) {
    workspaceOwner(person);
    const [row] = await this.storage.db.update(workspaceMembers).set({ role })
      .where(and(eq(workspaceMembers.tenant, tenant), eq(workspaceMembers.userId, userId))).returning({ userId: workspaceMembers.userId });
    if (!row) throw new NotFoundException('This person is not a member of this workspace.');
    return this.member(tenant, userId);
  }

  // An owner removes anyone who joined; anyone who joined may leave.
  async remove(person: WorkspacePerson | undefined, tenant: string, userId: string) {
    const signedIn = signedInPerson(person);
    const leaving = signedIn.userId === userId;
    if (!leaving) workspaceOwner(signedIn);
    const removed = await this.storage.db.delete(workspaceMembers)
      .where(and(eq(workspaceMembers.tenant, tenant), eq(workspaceMembers.userId, userId))).returning({ userId: workspaceMembers.userId });
    if (!removed.length) throw new NotFoundException('This person is not a member of this workspace.');
    return { status: true };
  }

  async owner(tenant: string) {
    const found = (await this.personalOwners([tenant])).get(tenant);
    return { ownerName: found?.name ?? null, ownerEmail: found?.email ?? null };
  }

  private async member(tenant: string, userId: string) {
    const found = (await this.members(tenant)).find(row => row.userId === userId);
    if (!found) throw new NotFoundException('This person is not a member of this workspace.');
    return found;
  }

  private async personalOwners(tenants: string[]) {
    const ids = tenants.map(personalOwnerId).filter((id): id is string => id !== null);
    const owners = new Map<string, { id: string; name: string; email: string }>();
    if (!ids.length) return owners;
    const rows = await this.storage.db.select({ id: authUser.id, name: authUser.name, email: authUser.email })
      .from(authUser).where(inArray(authUser.id, ids));
    for (const row of rows) owners.set(personalPrefix + row.id, row);
    return owners;
  }
}
