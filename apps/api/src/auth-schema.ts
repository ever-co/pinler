import { bigint, boolean, check, index, integer, pgTable, primaryKey, text, timestamp, unique, uuid } from 'drizzle-orm/pg-core';
import { sql } from 'drizzle-orm';

const time = (name: string) => timestamp(name, { mode: 'date', withTimezone: true });

export const authUser = pgTable('auth_users', {
  id: text('id').primaryKey(),
  name: text('name').notNull(),
  email: text('email').notNull().unique(),
  emailVerified: boolean('email_verified').notNull().default(false),
  image: text('image'),
  isAnonymous: boolean('is_anonymous').notNull().default(false),
  createdAt: time('created_at').notNull().defaultNow(),
  updatedAt: time('updated_at').notNull().defaultNow(),
});

// A visitor who started without an account. The row is reserved before the user exists and goes away with the user.
export const anonymousWorkspaces = pgTable('anonymous_workspaces', {
  id: uuid('id').primaryKey().defaultRandom(),
  userId: text('user_id').unique().references(() => authUser.id, { onDelete: 'cascade' }),
  tenant: text('tenant').unique(),
  clientKey: text('client_key').notNull(),
  challenge: text('challenge').notNull().unique(),
  projectsStarted: integer('projects_started').notNull().default(0),
  runsStarted: integer('runs_started').notNull().default(0),
  createdAt: time('created_at').notNull().defaultNow(),
  expiresAt: time('expires_at').notNull(),
}, table => [
  index('anonymous_workspaces_client_idx').on(table.clientKey, table.createdAt),
  index('anonymous_workspaces_expiry_idx').on(table.expiresAt),
]);

export const authSession = pgTable('auth_sessions', {
  id: text('id').primaryKey(),
  token: text('token').notNull().unique(),
  userId: text('user_id').notNull().references(() => authUser.id, { onDelete: 'cascade' }),
  expiresAt: time('expires_at').notNull(),
  createdAt: time('created_at').notNull().defaultNow(),
  updatedAt: time('updated_at').notNull().defaultNow(),
  ipAddress: text('ip_address'),
  userAgent: text('user_agent'),
}, table => [index('auth_sessions_user_idx').on(table.userId)]);

export const integrationKeys = pgTable('account_integration_keys', {
  id: uuid('id').primaryKey().defaultRandom(),
  userId: text('user_id').notNull().references(() => authUser.id, { onDelete: 'cascade' }),
  tenant: text('tenant').notNull(),
  name: text('name').notNull(),
  scope: text('scope', { enum: ['read', 'research'] }).notNull(),
  digest: text('digest').notNull().unique(),
  createdAt: time('created_at').notNull().defaultNow(),
  expiresAt: time('expires_at').notNull(),
  revokedAt: time('revoked_at'),
}, table => [
  index('account_integration_keys_owner_idx').on(table.userId, table.createdAt),
  check('account_integration_keys_scope_check', sql`${table.scope} in ('read','research')`),
]);

export const workspaceRoles = ['owner', 'editor', 'viewer'] as const;
export type WorkspaceRole = typeof workspaceRoles[number];

// People who joined a workspace that is not their own. The person whose personal workspace it is owns it without a
// row, and an operator binding still decides where a person lands first.
export const workspaceMembers = pgTable('workspace_members', {
  tenant: text('tenant').notNull(),
  userId: text('user_id').notNull().references(() => authUser.id, { onDelete: 'cascade' }),
  role: text('role', { enum: workspaceRoles }).notNull(),
  invitedBy: text('invited_by').references(() => authUser.id, { onDelete: 'set null' }),
  createdAt: time('created_at').notNull().defaultNow(),
}, table => [
  primaryKey({ columns: [table.tenant, table.userId] }),
  index('workspace_members_user_idx').on(table.userId),
  check('workspace_members_role_check', sql`${table.role} in ('owner','editor','viewer')`),
]);

// A one-time link to join a workspace. Only the hash of its token is kept.
export const workspaceInvitations = pgTable('workspace_invitations', {
  id: uuid('id').primaryKey().defaultRandom(),
  tenant: text('tenant').notNull(),
  role: text('role', { enum: workspaceRoles }).notNull(),
  tokenHash: text('token_hash').notNull().unique(),
  createdBy: text('created_by').references(() => authUser.id, { onDelete: 'set null' }),
  createdAt: time('created_at').notNull().defaultNow(),
  expiresAt: time('expires_at').notNull(),
  acceptedBy: text('accepted_by').references(() => authUser.id, { onDelete: 'set null' }),
  acceptedAt: time('accepted_at'),
  revokedAt: time('revoked_at'),
}, table => [
  index('workspace_invitations_tenant_idx').on(table.tenant, table.createdAt),
  check('workspace_invitations_role_check', sql`${table.role} in ('owner','editor','viewer')`),
]);

export const authAccount = pgTable('auth_accounts', {
  id: text('id').primaryKey(),
  accountId: text('account_id').notNull(),
  providerId: text('provider_id').notNull(),
  userId: text('user_id').notNull().references(() => authUser.id, { onDelete: 'cascade' }),
  accessToken: text('access_token'),
  refreshToken: text('refresh_token'),
  idToken: text('id_token'),
  accessTokenExpiresAt: time('access_token_expires_at'),
  refreshTokenExpiresAt: time('refresh_token_expires_at'),
  scope: text('scope'),
  password: text('password'),
  createdAt: time('created_at').notNull().defaultNow(),
  updatedAt: time('updated_at').notNull().defaultNow(),
}, table => [
  unique('auth_accounts_provider_subject').on(table.providerId, table.accountId),
  index('auth_accounts_user_idx').on(table.userId),
]);

export const authVerification = pgTable('auth_verifications', {
  id: text('id').primaryKey(),
  identifier: text('identifier').notNull(),
  value: text('value').notNull(),
  expiresAt: time('expires_at').notNull(),
  createdAt: time('created_at').notNull().defaultNow(),
  updatedAt: time('updated_at').notNull().defaultNow(),
}, table => [index('auth_verifications_identifier_idx').on(table.identifier)]);

export const authRateLimit = pgTable('auth_rate_limits', {
  id: text('id').primaryKey(),
  key: text('key').notNull().unique(),
  count: integer('count').notNull(),
  lastRequest: bigint('last_request', { mode: 'number' }).notNull(),
});
