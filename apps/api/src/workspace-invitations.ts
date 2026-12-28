import { ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { createHash, randomBytes } from 'node:crypto';
import { and, count, desc, eq, gt, isNull } from 'drizzle-orm';
import { authUser, workspaceInvitations, workspaceMembers, type WorkspaceRole } from './auth-schema.js';
import { ResearchDatabase } from './database.js';
import type { WorkspacePerson } from './access.js';
import { signedInPerson, WorkspaceMembers, workspaceOwner } from './workspace-members.js';

const invitationDays = 7;
const pendingLimit = 50;
const listLimit = 100;
const unusable = 'This invitation link is no longer valid. Ask the person who sent it for a new one.';

type InvitationRow = typeof workspaceInvitations.$inferSelect;
type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
export type InvitationStatus = 'pending' | 'accepted' | 'revoked' | 'expired';

const tokenHash = (token: string) => createHash('sha256').update(token).digest('hex');

function statusOf(row: InvitationRow, now: Date): InvitationStatus {
  if (row.acceptedAt) return 'accepted';
  if (row.revokedAt) return 'revoked';
  if (row.expiresAt <= now) return 'expired';
  return 'pending';
}

function invitationView(row: InvitationRow, now: Date) {
  return { id: row.id, role: row.role, status: statusOf(row, now), createdAt: row.createdAt.toISOString(),
    expiresAt: row.expiresAt.toISOString(), acceptedAt: row.acceptedAt?.toISOString() ?? null };
}

function pendingWhere(now: Date) {
  return and(isNull(workspaceInvitations.acceptedAt), isNull(workspaceInvitations.revokedAt), gt(workspaceInvitations.expiresAt, now));
}

@Injectable()
export class WorkspaceInvitations {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(WorkspaceMembers) private readonly members: WorkspaceMembers) {}

  async create(person: WorkspacePerson | undefined, tenant: string, role: WorkspaceRole) {
    const owner = workspaceOwner(person);
    const now = new Date();
    const [pending] = await this.storage.db.select({ total: count() }).from(workspaceInvitations)
      .where(and(eq(workspaceInvitations.tenant, tenant), pendingWhere(now)));
    if (pending!.total >= pendingLimit) {
      throw new ConflictException('This workspace already has ' + pendingLimit + ' open invitations. Revoke some before sending more.');
    }
    const token = randomBytes(32).toString('base64url');
    const expiresAt = new Date(now.getTime() + invitationDays * 86_400_000);
    const [row] = await this.storage.db.insert(workspaceInvitations)
      .values({ tenant, role, tokenHash: tokenHash(token), createdBy: owner.userId, createdAt: now, expiresAt }).returning();
    return { invitation: invitationView(row!, now), token };
  }

  async list(person: WorkspacePerson | undefined, tenant: string) {
    workspaceOwner(person);
    const now = new Date();
    const rows = await this.storage.db.select().from(workspaceInvitations).where(eq(workspaceInvitations.tenant, tenant))
      .orderBy(desc(workspaceInvitations.createdAt), desc(workspaceInvitations.id)).limit(listLimit);
    return rows.map(row => invitationView(row, now));
  }

  async revoke(person: WorkspacePerson | undefined, tenant: string, id: string) {
    workspaceOwner(person);
    const now = new Date();
    const scoped = and(eq(workspaceInvitations.id, id), eq(workspaceInvitations.tenant, tenant));
    const [row] = await this.storage.db.select().from(workspaceInvitations).where(scoped);
    if (!row) throw new NotFoundException('This invitation was not found.');
    if (statusOf(row, now) !== 'pending') return invitationView(row, now);
    const [revoked] = await this.storage.db.update(workspaceInvitations).set({ revokedAt: now }).where(scoped).returning();
    return invitationView(revoked!, now);
  }

  // What the link offers, so the person can decide before joining.
  async preview(person: WorkspacePerson | undefined, token: string) {
    signedInPerson(person);
    const row = await this.storage.db.transaction(tx => this.usable(tx, token, new Date()));
    const invitedBy = await this.inviter(row.createdBy);
    const owner = await this.members.owner(row.tenant);
    return { tenant: row.tenant, role: row.role, expiresAt: row.expiresAt.toISOString(), invitedBy, ...owner };
  }

  async accept(person: WorkspacePerson | undefined, token: string) {
    const signedIn = signedInPerson(person);
    const now = new Date();
    return this.storage.db.transaction(async tx => {
      const row = await this.usable(tx, token, now);
      if (row.tenant === signedIn.ownTenant) throw new ConflictException('This workspace is already yours.');
      const [existing] = await tx.select({ role: workspaceMembers.role }).from(workspaceMembers)
        .where(and(eq(workspaceMembers.tenant, row.tenant), eq(workspaceMembers.userId, signedIn.userId)));
      if (existing) throw new ConflictException('You are already a member of this workspace.');
      const claimed = await tx.update(workspaceInvitations).set({ acceptedAt: now, acceptedBy: signedIn.userId })
        .where(and(eq(workspaceInvitations.id, row.id), pendingWhere(now))).returning({ id: workspaceInvitations.id });
      if (!claimed.length) throw new NotFoundException(unusable);
      await tx.insert(workspaceMembers).values({ tenant: row.tenant, userId: signedIn.userId, role: row.role,
        invitedBy: row.createdBy, createdAt: now });
      return { tenant: row.tenant, role: row.role };
    });
  }

  private async usable(tx: Transaction, token: string, now: Date) {
    const [row] = await tx.select().from(workspaceInvitations).where(eq(workspaceInvitations.tokenHash, tokenHash(token)));
    const valid = row !== undefined && statusOf(row, now) === 'pending';
    if (!valid) throw new NotFoundException(unusable);
    return row;
  }

  private async inviter(userId: string | null) {
    if (!userId) return null;
    const [row] = await this.storage.db.select({ name: authUser.name, email: authUser.email }).from(authUser).where(eq(authUser.id, userId));
    return row ?? null;
  }
}
