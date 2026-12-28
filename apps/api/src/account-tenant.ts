import { createHash } from 'node:crypto';

// Machine tenants use a restricted slug. Personal tenant IDs use a separate namespace.
export function personalTenant(userId: string) {
  return 'user:' + userId;
}
export const isPersonalTenant = (tenant: string) => tenant.startsWith('user:');

export function chatWorkspaceRef(tenant: string) {
  return createHash('sha256').update('pinler:chat-workspace:v1\0' + tenant).digest('hex');
}
